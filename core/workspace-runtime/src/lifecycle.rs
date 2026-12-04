//! The Workspace lifecycle skeleton.
//!
//! `docs/03-workspace.md` names nine lifecycle operations a Workspace moves
//! through: Create, Initialize, Execute, Extend, Adapt, Persist, Restore, Clone
//! and Terminate. This module turns that list into a small, testable phase
//! machine ([`Lifecycle`]) and the runtime that drives it ([`WorkspaceRuntime`]).
//!
//! Stage 0 keeps the effects minimal on purpose. Create, Initialize, Execute and
//! Terminate move the phase; Extend binds a Capability; Persist and Restore
//! round-trip the Workspace version; Clone duplicates the environment. Adapt
//! applies a change plan as a transaction
//! ([10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)):
//! the change is staged against a candidate copy and committed only after it
//! passes its test, so a failed change rolls back to the previous version
//! ([`crate::transaction`]).

use core::fmt;

use adaptive_core::{
    AdaptationPlan, CapabilityId, Migration, Workspace, WorkspaceId, WorkspaceVersion,
};
use adaptive_vm::{CallContext, Value, ValueType, VerifiedModule};

use crate::executor::{ExecutionError, Executor, Trust};
use crate::transaction::{PlanError, bumped, stage};

/// A Workspace lifecycle operation (`docs/03-workspace.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Create the task environment.
    Create,
    /// Configure the needed Capabilities and engines.
    Initialize,
    /// Run the task.
    Execute,
    /// Add functionality.
    Extend,
    /// Change structure and interface.
    Adapt,
    /// Save state.
    Persist,
    /// Recover a previous state.
    Restore,
    /// Duplicate the environment.
    Clone,
    /// End the environment.
    Terminate,
}

impl Operation {
    /// The operation's name, as written in `docs/03-workspace.md`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Create => "Create",
            Self::Initialize => "Initialize",
            Self::Execute => "Execute",
            Self::Extend => "Extend",
            Self::Adapt => "Adapt",
            Self::Persist => "Persist",
            Self::Restore => "Restore",
            Self::Clone => "Clone",
            Self::Terminate => "Terminate",
        }
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The lifecycle phase a Workspace is in.
///
/// The phase tracks how far a Workspace has progressed so the runtime can reject
/// an operation that is out of order — running before initialising, or acting on
/// a terminated environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// The environment exists but is not yet configured (after Create).
    Created,
    /// The needed Capabilities and engines are configured (after Initialize).
    Initialized,
    /// The task has run at least once (after a successful Execute).
    Running,
    /// The environment has ended (after Terminate).
    Terminated,
}

impl Lifecycle {
    /// Whether the Workspace is still alive (not terminated).
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Terminated)
    }

    /// Whether the needed Capabilities and engines are configured.
    #[must_use]
    pub const fn is_configured(self) -> bool {
        matches!(self, Self::Initialized | Self::Running)
    }

    /// Whether `operation` may run in this phase.
    ///
    /// Create constructs the environment rather than transitioning it, so it is
    /// not allowed by any phase; it is the constructor.
    const fn allows(self, operation: Operation) -> bool {
        match operation {
            Operation::Create => false,
            Operation::Initialize => matches!(self, Self::Created),
            Operation::Execute
            | Operation::Extend
            | Operation::Adapt
            | Operation::Persist
            | Operation::Restore
            | Operation::Clone => self.is_configured(),
            Operation::Terminate => self.is_active(),
        }
    }
}

impl fmt::Display for Lifecycle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Created => "Created",
            Self::Initialized => "Initialized",
            Self::Running => "Running",
            Self::Terminated => "Terminated",
        };
        f.write_str(name)
    }
}

/// A lifecycle operation was attempted in a phase that does not allow it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LifecycleError {
    /// The operation that was attempted.
    pub operation: Operation,
    /// The phase the Workspace was in.
    pub phase: Lifecycle,
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "operation {} is not valid while the Workspace is {}",
            self.operation, self.phase
        )
    }
}

impl std::error::Error for LifecycleError {}

/// A reason a lifecycle operation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    /// The operation is not valid in the current lifecycle phase.
    Lifecycle(LifecycleError),
    /// The execution backend rejected or failed the module call.
    Execution(ExecutionError),
    /// The gate module call failed; the gated Capability was **not** run.
    Gate(ExecutionError),
    /// The gate module did not return a `Bool`; the gated Capability was **not**
    /// run. The verifier makes this unreachable for a compiled gate, but it is
    /// reported rather than trusted.
    GateResult {
        /// The type the gate returned, or `None` when it returned nothing.
        found: Option<ValueType>,
    },
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lifecycle(error) => write!(f, "{error}"),
            Self::Execution(error) => write!(f, "{error}"),
            Self::Gate(error) => write!(f, "gate call failed: {error}"),
            Self::GateResult { found: Some(ty) } => {
                write!(f, "gate must return Bool, found {ty}")
            }
            Self::GateResult { found: None } => {
                f.write_str("gate must return Bool, found no result")
            }
        }
    }
}

impl std::error::Error for RuntimeError {}

impl From<LifecycleError> for RuntimeError {
    fn from(error: LifecycleError) -> Self {
        Self::Lifecycle(error)
    }
}

impl From<ExecutionError> for RuntimeError {
    fn from(error: ExecutionError) -> Self {
        Self::Execution(error)
    }
}

/// A reason an adaptation transaction failed
/// ([10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)).
///
/// A failure means the change was **rolled back**: the Workspace is left at its
/// previous consistent version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdaptError {
    /// The operation is not valid in the current lifecycle phase.
    Lifecycle(LifecycleError),
    /// The plan is not valid against the current composition (step 3).
    Plan(PlanError),
    /// The staged change was rejected by its test (step 5); the Workspace was
    /// rolled back.
    TestFailed,
}

impl fmt::Display for AdaptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lifecycle(error) => write!(f, "{error}"),
            Self::Plan(error) => write!(f, "{error}"),
            Self::TestFailed => f.write_str("the staged change failed its test"),
        }
    }
}

impl std::error::Error for AdaptError {}

impl From<LifecycleError> for AdaptError {
    fn from(error: LifecycleError) -> Self {
        Self::Lifecycle(error)
    }
}

impl From<PlanError> for AdaptError {
    fn from(error: PlanError) -> Self {
        Self::Plan(error)
    }
}

/// How the **three-step state policy** preserved a change's state
/// ([07-execution-model.md](../../docs/07-execution-model.md), #74).
///
/// The test step of an adaptation transaction returns this to the runtime. The
/// caller no longer reports a bare pass/fail: it MUST name *which* step of the
/// policy preserved the state, so a direct migration and a re-derivation are
/// distinguishable and the runtime owns the commit-or-reject decision the result
/// drives. A change that carries no state trivially satisfies step 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatePreservation {
    /// Step 1: the existing state was moved directly into the new Capability.
    Migrated,
    /// Step 2: the state was reconstructed from the original inputs or stored
    /// data.
    ReDerived,
    /// Step 3: neither method could preserve the state safely; the change is
    /// rejected and rolled back.
    Rejected,
}

impl StatePreservation {
    /// Whether the state was preserved, so the change may commit.
    #[must_use]
    pub const fn preserves_state(self) -> bool {
        matches!(self, Self::Migrated | Self::ReDerived)
    }
}

/// The result of a committed adaptation transaction
/// ([10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)).
///
/// A committed transaction never reports [`StatePreservation::Rejected`] — that
/// outcome rolls back instead — so `state` is [`StatePreservation::Migrated`] or
/// [`StatePreservation::ReDerived`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdaptOutcome {
    /// The Workspace version after the commit.
    pub version: WorkspaceVersion,
    /// How the three-step state policy preserved the state.
    pub state: StatePreservation,
}

/// The outcome of a gated Capability execution.
#[derive(Clone, Debug, PartialEq)]
pub enum GateOutcome {
    /// The gate passed and the Capability ran, producing this result.
    Executed(Option<Value>),
    /// The gate blocked the Capability; it did not run.
    Blocked,
}

/// The runtime that manages one Workspace's lifecycle and execution.
///
/// It owns the [`Workspace`] and talks to a module only through an [`Executor`],
/// so the Stage 0 in-process backend can be replaced without changing the
/// lifecycle ([`crate::executor`]).
#[derive(Clone, Debug)]
pub struct WorkspaceRuntime<E: Executor> {
    workspace: Workspace,
    lifecycle: Lifecycle,
    executor: E,
}

impl<E: Executor> WorkspaceRuntime<E> {
    /// **Create** — makes the task environment.
    ///
    /// The Workspace starts in [`Lifecycle::Created`].
    #[must_use]
    pub fn create(workspace: Workspace, executor: E) -> Self {
        Self {
            workspace,
            lifecycle: Lifecycle::Created,
            executor,
        }
    }

    /// **Initialize** — configures the needed Capabilities and engines.
    ///
    /// # Errors
    ///
    /// Fails unless the Workspace is [`Lifecycle::Created`].
    pub fn initialize(&mut self) -> Result<(), LifecycleError> {
        self.guard(Operation::Initialize)?;
        self.lifecycle = Lifecycle::Initialized;
        Ok(())
    }

    /// **Execute** — runs `module` through the execution interface.
    ///
    /// A successful call moves the Workspace to [`Lifecycle::Running`]; a
    /// rejected or failed call leaves the phase unchanged.
    ///
    /// # Errors
    ///
    /// Fails when the Workspace is not configured, or when the backend rejects
    /// or fails the call.
    pub fn execute(
        &mut self,
        module: &VerifiedModule<'_>,
        trust: Trust,
        args: &[Value],
        context: &CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.guard(Operation::Execute)?;
        let result = self.executor.execute(module, trust, args, context)?;
        self.lifecycle = Lifecycle::Running;
        Ok(result)
    }

    /// **Execute** a gated Capability: run its gate first, then the Capability.
    ///
    /// The `gate` module is evaluated through the execution interface with
    /// [`Trust::Trusted`] (a gate is compiler-generated). The Capability runs
    /// only when the gate returns `true`; a `false` result blocks it and leaves
    /// the lifecycle phase unchanged. A gate error is reported as
    /// [`RuntimeError::Gate`] and a non-`Bool` result as
    /// [`RuntimeError::GateResult`]; in both cases the Capability is **not** run
    /// (fail-closed, `docs/06-adaptive-compiler.md`).
    ///
    /// # Errors
    ///
    /// Fails when the Workspace is not configured, when the gate call fails,
    /// when the gate does not return a `Bool`, or when the Capability call fails.
    pub fn execute_gated(
        &mut self,
        gate: &VerifiedModule<'_>,
        gate_args: &[Value],
        module: &VerifiedModule<'_>,
        trust: Trust,
        args: &[Value],
        context: &CallContext,
    ) -> Result<GateOutcome, RuntimeError> {
        self.guard(Operation::Execute)?;
        let decision = self
            .executor
            .execute(gate, Trust::Trusted, gate_args, context)
            .map_err(RuntimeError::Gate)?;
        let allowed = match decision {
            Some(Value::Bool(allowed)) => allowed,
            other => {
                return Err(RuntimeError::GateResult {
                    found: other.map(|value| value.value_type()),
                });
            }
        };
        if !allowed {
            return Ok(GateOutcome::Blocked);
        }
        let result = self.executor.execute(module, trust, args, context)?;
        self.lifecycle = Lifecycle::Running;
        Ok(GateOutcome::Executed(result))
    }

    /// **Extend** — adds functionality by binding a Capability.
    ///
    /// # Errors
    ///
    /// Fails unless the Workspace is configured.
    pub fn extend(&mut self, capability: CapabilityId) -> Result<(), LifecycleError> {
        self.guard(Operation::Extend)?;
        self.workspace.bind(capability);
        Ok(())
    }

    /// **Adapt** — applies a change plan as a transaction.
    ///
    /// The change is prepared against a candidate copy of the Workspace and the
    /// running Workspace is replaced only when the candidate's `test` preserves
    /// its state
    /// ([10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)).
    /// If the plan is invalid against the current composition, or `test` returns
    /// [`StatePreservation::Rejected`], the change is rolled back and the
    /// Workspace is left at its previous consistent version. The version increment
    /// `bump` is applied at **commit**, so a previewed or rolled-back change does
    /// not advance the version. The committed [`AdaptOutcome`] — the version and
    /// the state-preservation step — is returned on success.
    ///
    /// `test` is step 5 of the procedure: the check that the changed environment
    /// is correct. The PoC plugs its two-layer verification in here
    /// ([13-poc.md](../../docs/13-poc.md)). It receives the candidate and the
    /// plan's **validated** `migrate` declarations — the state owner's instruction
    /// for the state transfer, in plan order
    /// ([07-execution-model.md](../../docs/07-execution-model.md)) — so it does
    /// not read them back out of the plan itself. It returns the
    /// [`StatePreservation`] the policy reached; the runtime commits only when the
    /// state was preserved and otherwise rolls back.
    ///
    /// # Errors
    ///
    /// Fails when the Workspace is not configured, when the plan is invalid, or
    /// when `test` rejects the staged change.
    pub fn adapt(
        &mut self,
        plan: &AdaptationPlan,
        bump: WorkspaceVersion,
        test: impl FnOnce(&Workspace, &[Migration]) -> StatePreservation,
    ) -> Result<AdaptOutcome, AdaptError> {
        self.guard(Operation::Adapt)?; // phase
        let snapshot = self.workspace.clone(); // 1. Snapshot
        let staged = stage(&snapshot, plan)?; // 3. Validate + 4. Stage
        let state = test(&staged.workspace, &staged.migrations); // 5. Test
        if !state.preserves_state() {
            // 5. Test rejected the change
            return Err(AdaptError::TestFailed); // 7. Rollback (discard the candidate)
        }
        let mut candidate = staged.workspace; // 6. Commit: the tested candidate
        candidate.version = bumped(snapshot.version, bump); // 6. Commit: increment at commit
        self.workspace = candidate; // 6. Commit (atomic swap)
        Ok(AdaptOutcome {
            version: self.workspace.version,
            state,
        })
    }

    /// **Persist** — returns the Workspace version to save.
    ///
    /// # Errors
    ///
    /// Fails unless the Workspace is configured.
    pub fn persist(&mut self) -> Result<WorkspaceVersion, LifecycleError> {
        self.guard(Operation::Persist)?;
        Ok(self.workspace.version)
    }

    /// **Restore** — recovers a previously persisted version.
    ///
    /// # Errors
    ///
    /// Fails unless the Workspace is configured.
    pub fn restore(&mut self, version: WorkspaceVersion) -> Result<(), LifecycleError> {
        self.guard(Operation::Restore)?;
        self.workspace.version = version;
        Ok(())
    }

    /// **Terminate** — ends the environment.
    ///
    /// # Errors
    ///
    /// Fails when the Workspace is already terminated.
    pub fn terminate(&mut self) -> Result<(), LifecycleError> {
        self.guard(Operation::Terminate)?;
        self.lifecycle = Lifecycle::Terminated;
        Ok(())
    }

    /// The Workspace this runtime manages.
    #[must_use]
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// The current lifecycle phase.
    #[must_use]
    pub fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
    }

    fn guard(&self, operation: Operation) -> Result<(), LifecycleError> {
        if self.lifecycle.allows(operation) {
            Ok(())
        } else {
            Err(LifecycleError {
                operation,
                phase: self.lifecycle,
            })
        }
    }
}

impl<E: Executor + Clone> WorkspaceRuntime<E> {
    /// **Clone** — duplicates the environment under a new [`WorkspaceId`].
    ///
    /// The clone copies the composition and version and starts fresh in
    /// [`Lifecycle::Created`].
    ///
    /// # Errors
    ///
    /// Fails unless the Workspace is configured.
    pub fn clone_workspace(&self, id: WorkspaceId) -> Result<Self, LifecycleError> {
        self.guard(Operation::Clone)?;
        let mut workspace = self.workspace.clone();
        workspace.id = id;
        Ok(Self {
            workspace,
            lifecycle: Lifecycle::Created,
            executor: self.executor.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use adaptive_core::{
        AdaptationPlan, CapabilityId, Migration, PlanOp, TaskGoal, Workspace, WorkspaceId,
        WorkspaceVersion,
    };
    use adaptive_vm::{
        AbiDeclaration, AbiVersion, CallContext, Instruction, Module, Value, ValueType, verify,
    };

    use super::{
        AdaptError, GateOutcome, Lifecycle, LifecycleError, Operation, RuntimeError,
        StatePreservation, WorkspaceRuntime,
    };
    use crate::executor::{ExecutionError, InProcessExecutor, Trust};
    use crate::transaction::PlanError;

    fn workspace(id: u64) -> Workspace {
        Workspace::new(WorkspaceId::new(id), TaskGoal::new("analyse sales"))
    }

    fn add_module() -> Module {
        Module {
            abi: AbiDeclaration::new(
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
            ),
            param_count: 2,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int, ValueType::Int],
            code: vec![
                Instruction::LoadLocal(0),
                Instruction::LoadLocal(1),
                Instruction::AddInt,
                Instruction::Return,
            ],
        }
    }

    fn initialized() -> WorkspaceRuntime<InProcessExecutor> {
        let mut runtime = WorkspaceRuntime::create(workspace(1), InProcessExecutor::new());
        runtime.initialize().expect("initialize succeeds");
        runtime
    }

    #[test]
    fn create_starts_in_the_created_phase() {
        let runtime = WorkspaceRuntime::create(workspace(1), InProcessExecutor::new());
        assert_eq!(runtime.lifecycle(), Lifecycle::Created);
        assert_eq!(runtime.workspace().id, WorkspaceId::new(1));
    }

    #[test]
    fn initialize_moves_created_to_initialized() {
        let mut runtime = WorkspaceRuntime::create(workspace(1), InProcessExecutor::new());
        runtime.initialize().expect("initialize succeeds");
        assert_eq!(runtime.lifecycle(), Lifecycle::Initialized);
    }

    #[test]
    fn initialize_is_rejected_once_initialized() {
        let mut runtime = initialized();
        assert_eq!(
            runtime.initialize(),
            Err(LifecycleError {
                operation: Operation::Initialize,
                phase: Lifecycle::Initialized,
            })
        );
    }

    #[test]
    fn execute_before_initialize_is_rejected() {
        let module = add_module();
        let verified = verify(&module).expect("module verifies");
        let mut runtime = WorkspaceRuntime::create(workspace(1), InProcessExecutor::new());

        let result = runtime.execute(
            &verified,
            Trust::Trusted,
            &[Value::Int(2), Value::Int(3)],
            &CallContext::default(),
        );

        assert_eq!(
            result,
            Err(RuntimeError::Lifecycle(LifecycleError {
                operation: Operation::Execute,
                phase: Lifecycle::Created,
            }))
        );
    }

    #[test]
    fn a_successful_execute_moves_to_running() {
        let module = add_module();
        let verified = verify(&module).expect("module verifies");
        let mut runtime = initialized();

        let result = runtime
            .execute(
                &verified,
                Trust::Trusted,
                &[Value::Int(2), Value::Int(3)],
                &CallContext::default(),
            )
            .expect("trusted call succeeds");

        assert_eq!(result, Some(Value::Int(5)));
        assert_eq!(runtime.lifecycle(), Lifecycle::Running);
    }

    #[test]
    fn a_rejected_execute_leaves_the_phase_unchanged() {
        let module = add_module();
        let verified = verify(&module).expect("module verifies");
        let mut runtime = initialized();

        let result = runtime.execute(
            &verified,
            Trust::Untrusted,
            &[Value::Int(2), Value::Int(3)],
            &CallContext::default(),
        );

        assert_eq!(
            result,
            Err(RuntimeError::Execution(ExecutionError::UntrustedCode))
        );
        assert_eq!(runtime.lifecycle(), Lifecycle::Initialized);
    }

    #[test]
    fn extend_binds_a_capability() {
        let mut runtime = initialized();
        runtime
            .extend(CapabilityId::new(10))
            .expect("extend succeeds");
        assert_eq!(runtime.workspace().capabilities.len(), 1);
    }

    #[test]
    fn persist_returns_and_restore_sets_the_version() {
        let mut runtime = initialized();
        let version = WorkspaceVersion {
            software: 2,
            ..WorkspaceVersion::default()
        };
        runtime.restore(version).expect("restore succeeds");
        assert_eq!(runtime.persist().expect("persist succeeds"), version);
    }

    #[test]
    fn clone_duplicates_under_a_new_id_in_the_created_phase() {
        let mut runtime = initialized();
        runtime
            .extend(CapabilityId::new(10))
            .expect("extend succeeds");

        let clone = runtime
            .clone_workspace(WorkspaceId::new(2))
            .expect("clone succeeds");

        assert_eq!(clone.workspace().id, WorkspaceId::new(2));
        assert_eq!(clone.workspace().capabilities.len(), 1);
        assert_eq!(clone.lifecycle(), Lifecycle::Created);
    }

    #[test]
    fn terminate_ends_the_environment() {
        let mut runtime = initialized();
        runtime.terminate().expect("terminate succeeds");
        assert_eq!(runtime.lifecycle(), Lifecycle::Terminated);

        assert_eq!(
            runtime.extend(CapabilityId::new(10)),
            Err(LifecycleError {
                operation: Operation::Extend,
                phase: Lifecycle::Terminated,
            })
        );
    }

    fn gate_module() -> Module {
        Module {
            abi: AbiDeclaration::new(
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
            ),
            param_count: 1,
            result: Some(ValueType::Bool),
            locals: vec![ValueType::Bool],
            code: vec![Instruction::LoadLocal(0), Instruction::Return],
        }
    }

    #[test]
    fn a_passing_gate_runs_the_capability() {
        let gate = gate_module();
        let gate = verify(&gate).expect("gate verifies");
        let module = add_module();
        let module = verify(&module).expect("module verifies");
        let mut runtime = initialized();

        let outcome = runtime
            .execute_gated(
                &gate,
                &[Value::Bool(true)],
                &module,
                Trust::Trusted,
                &[Value::Int(2), Value::Int(3)],
                &CallContext::default(),
            )
            .expect("gated execute succeeds");

        assert_eq!(outcome, GateOutcome::Executed(Some(Value::Int(5))));
        assert_eq!(runtime.lifecycle(), Lifecycle::Running);
    }

    #[test]
    fn a_blocking_gate_does_not_run_the_capability() {
        let gate = gate_module();
        let gate = verify(&gate).expect("gate verifies");
        let module = add_module();
        let module = verify(&module).expect("module verifies");
        let mut runtime = initialized();

        let outcome = runtime
            .execute_gated(
                &gate,
                &[Value::Bool(false)],
                &module,
                Trust::Trusted,
                &[Value::Int(2), Value::Int(3)],
                &CallContext::default(),
            )
            .expect("gated execute succeeds");

        assert_eq!(outcome, GateOutcome::Blocked);
        assert_eq!(runtime.lifecycle(), Lifecycle::Initialized);
    }

    #[test]
    fn a_gate_error_is_distinct_and_does_not_run_the_capability() {
        let gate = gate_module();
        let gate = verify(&gate).expect("gate verifies");
        let module = add_module();
        let module = verify(&module).expect("module verifies");
        let mut runtime = initialized();

        // The gate expects a Bool, so an Int argument is rejected by the ABI
        // check before the Capability runs.
        let result = runtime.execute_gated(
            &gate,
            &[Value::Int(1)],
            &module,
            Trust::Trusted,
            &[Value::Int(2), Value::Int(3)],
            &CallContext::default(),
        );

        assert!(matches!(result, Err(RuntimeError::Gate(_))));
        assert_eq!(runtime.lifecycle(), Lifecycle::Initialized);
    }

    fn bump_software() -> WorkspaceVersion {
        WorkspaceVersion {
            software: 1,
            ..WorkspaceVersion::default()
        }
    }

    #[test]
    fn adapt_commits_a_change_and_bumps_the_version() {
        let mut runtime = initialized();
        runtime
            .extend(CapabilityId::new(10))
            .expect("extend succeeds");
        let plan = AdaptationPlan::new(vec![PlanOp::Bind(CapabilityId::new(20))]);

        let outcome = runtime
            .adapt(&plan, bump_software(), |_, _| StatePreservation::Migrated)
            .expect("adapt commits");

        assert_eq!(outcome.version.software, 1);
        assert_eq!(outcome.state, StatePreservation::Migrated);
        assert_eq!(runtime.workspace().capabilities.len(), 2);
        assert_eq!(runtime.workspace().version.software, 1);
    }

    #[test]
    fn the_test_step_receives_the_validated_migrations_in_plan_order() {
        let mut runtime = initialized();
        runtime
            .extend(CapabilityId::new(10))
            .expect("extend succeeds");
        let plan = AdaptationPlan::new(vec![
            PlanOp::Bind(CapabilityId::new(20)),
            PlanOp::Migrate(Migration::new(
                CapabilityId::new(10),
                CapabilityId::new(20),
                true,
            )),
            PlanOp::Migrate(Migration::new(
                CapabilityId::new(20),
                CapabilityId::new(10),
                false,
            )),
        ]);

        let mut seen = Vec::new();
        runtime
            .adapt(&plan, bump_software(), |_candidate, migrations| {
                seen = migrations.to_vec();
                StatePreservation::ReDerived
            })
            .expect("adapt commits");

        assert_eq!(
            seen,
            vec![
                Migration::new(CapabilityId::new(10), CapabilityId::new(20), true),
                Migration::new(CapabilityId::new(20), CapabilityId::new(10), false),
            ]
        );
    }

    #[test]
    fn a_failed_test_rolls_back_and_leaves_the_workspace_unchanged() {
        let mut runtime = initialized();
        runtime
            .extend(CapabilityId::new(10))
            .expect("extend succeeds");
        let before = runtime.workspace().clone();
        let plan = AdaptationPlan::new(vec![PlanOp::Bind(CapabilityId::new(20))]);

        let result = runtime.adapt(&plan, bump_software(), |_, _| StatePreservation::Rejected);

        assert_eq!(result, Err(AdaptError::TestFailed));
        assert_eq!(runtime.workspace(), &before);
    }

    #[test]
    fn an_invalid_plan_is_rejected_and_leaves_the_workspace_unchanged() {
        let mut runtime = initialized();
        runtime
            .extend(CapabilityId::new(10))
            .expect("extend succeeds");
        let before = runtime.workspace().clone();
        // Capability 10 is already bound.
        let plan = AdaptationPlan::new(vec![PlanOp::Bind(CapabilityId::new(10))]);

        let result = runtime.adapt(&plan, bump_software(), |_, _| StatePreservation::Migrated);

        assert_eq!(
            result,
            Err(AdaptError::Plan(PlanError::AlreadyBound {
                capability: CapabilityId::new(10),
            }))
        );
        assert_eq!(runtime.workspace(), &before);
    }

    #[test]
    fn adapt_before_initialize_is_rejected() {
        let plan = AdaptationPlan::new(vec![PlanOp::Bind(CapabilityId::new(20))]);
        let mut runtime = WorkspaceRuntime::create(workspace(1), InProcessExecutor::new());

        let result = runtime.adapt(&plan, bump_software(), |_, _| StatePreservation::Migrated);

        assert_eq!(
            result,
            Err(AdaptError::Lifecycle(LifecycleError {
                operation: Operation::Adapt,
                phase: Lifecycle::Created,
            }))
        );
    }
}

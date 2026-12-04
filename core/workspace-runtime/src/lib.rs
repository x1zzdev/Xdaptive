//! The Stage 0 Workspace runtime skeleton.
//!
//! The Workspace runtime executes and manages the lifecycle of a task
//! environment (`docs/02-architecture.md`, L5). This crate is the minimal
//! skeleton the PoC attaches to:
//!
//! - the lifecycle phase machine and the runtime that drives it
//!   ([`WorkspaceRuntime`], [`Lifecycle`]) over the nine operations named in
//!   `docs/03-workspace.md`;
//! - the **execution interface** ([`Executor`]) the runtime calls a module
//!   through, with the Stage 0 in-process [`InProcessExecutor`] for trusted code
//!   ([RFC 0002](../../docs/rfc/0002-stage0-execution-contract.md),
//!   `docs/07-execution-model.md`);
//! - the **adaptation transaction** ([`AdaptationPlan`]) that applies a change
//!   as a snapshot-stage-test-commit sequence, rolling back on failure
//!   (`docs/10-adaptation-transactions.md`).
//!
//! Stage 0 runs only trusted, self-written code, in-process; this crate does not
//! claim process isolation or a VM sandbox. The execution interface exists so a
//! process executor can be added in Stage 1 without redesigning the runtime.

mod executor;
mod lifecycle;
mod transaction;

pub use adaptive_core::{AdaptationPlan, PlanOp};
pub use executor::{ExecutionError, Executor, InProcessExecutor, Trust};
pub use lifecycle::{
    AdaptError, AdaptOutcome, GateOutcome, Lifecycle, LifecycleError, Operation, RuntimeError,
    StatePreservation, WorkspaceRuntime,
};
pub use transaction::PlanError;

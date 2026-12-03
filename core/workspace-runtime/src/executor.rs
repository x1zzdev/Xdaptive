//! The execution interface: where a module runs.
//!
//! [RFC 0002](../../docs/rfc/0002-stage0-execution-contract.md) fixes that
//! Stage 0 runs only trusted, self-written code, in-process, behind an
//! **execution interface** so a process executor can be added in Stage 1
//! without redesigning the runtime (`docs/07-execution-model.md`). The Workspace
//! runtime talks to a module only through [`Executor`], so the in-process
//! [`InProcessExecutor`] can be replaced without touching the lifecycle.

use core::fmt;

use adaptive_vm::{CallContext, CallError, RUNTIME_ABI, Value, VerifiedModule};

/// Whether a module's code may run through the Stage 0 in-process path.
///
/// Stage 0 permits in-process execution **exclusively** for trusted,
/// self-written code. Untrusted or model-generated code MUST NOT run through the
/// trusted in-process path (RFC 0002, `docs/07-execution-model.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// Self-written code, trusted for the in-process executor.
    Trusted,
    /// Code whose provenance is not trusted, for example model-generated code.
    Untrusted,
}

/// A reason an execution request was rejected or failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecutionError {
    /// The backend does not run untrusted code through this path.
    UntrustedCode,
    /// The module call itself failed: an incompatible ABI, arguments that do
    /// not match the parameters, an exceeded budget, or a runtime fault.
    Call(CallError),
}

impl fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UntrustedCode => {
                f.write_str("untrusted code must not run through the in-process path")
            }
            Self::Call(error) => write!(f, "module call failed: {error}"),
        }
    }
}

impl std::error::Error for ExecutionError {}

impl From<CallError> for ExecutionError {
    fn from(error: CallError) -> Self {
        Self::Call(error)
    }
}

/// The abstraction boundary that runs a module.
///
/// The Workspace runtime calls a module only through this trait. Stage 0 has one
/// implementation, [`InProcessExecutor`]; a process executor and, later, a
/// hardened VM sandbox implement the same trait without a runtime redesign
/// (`docs/07-execution-model.md`).
pub trait Executor {
    /// Runs `module` with `args` under `context` and returns its result.
    ///
    /// # Errors
    ///
    /// Returns [`ExecutionError`] when `trust` is not accepted by this backend
    /// or when the module call fails.
    fn execute(
        &mut self,
        module: &VerifiedModule<'_>,
        trust: Trust,
        args: &[Value],
        context: &CallContext,
    ) -> Result<Option<Value>, ExecutionError>;
}

/// The Stage 0 in-process executor for trusted, self-written code.
///
/// It delegates to the verified bytecode module's ABI call path and refuses
/// anything that is not [`Trust::Trusted`]. It provides **no** process isolation
/// or sandbox, and does not claim to.
#[derive(Clone, Copy, Debug, Default)]
pub struct InProcessExecutor;

impl InProcessExecutor {
    /// Creates the Stage 0 in-process executor.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Executor for InProcessExecutor {
    fn execute(
        &mut self,
        module: &VerifiedModule<'_>,
        trust: Trust,
        args: &[Value],
        context: &CallContext,
    ) -> Result<Option<Value>, ExecutionError> {
        if trust != Trust::Trusted {
            return Err(ExecutionError::UntrustedCode);
        }
        module
            .invoke(RUNTIME_ABI, context, args)
            .map_err(ExecutionError::Call)
    }
}

#[cfg(test)]
mod tests {
    use adaptive_vm::{
        AbiDeclaration, AbiVersion, CallContext, Instruction, Module, Value, ValueType, verify,
    };

    use super::{ExecutionError, Executor, InProcessExecutor, Trust};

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

    #[test]
    fn trusted_code_runs_in_process() {
        let module = add_module();
        let verified = verify(&module).expect("module verifies");
        let mut executor = InProcessExecutor::new();

        let result = executor
            .execute(
                &verified,
                Trust::Trusted,
                &[Value::Int(2), Value::Int(3)],
                &CallContext::default(),
            )
            .expect("trusted call succeeds");

        assert_eq!(result, Some(Value::Int(5)));
    }

    #[test]
    fn untrusted_code_is_rejected_before_it_runs() {
        let module = add_module();
        let verified = verify(&module).expect("module verifies");
        let mut executor = InProcessExecutor::new();

        let result = executor.execute(
            &verified,
            Trust::Untrusted,
            &[Value::Int(2), Value::Int(3)],
            &CallContext::default(),
        );

        assert_eq!(result, Err(ExecutionError::UntrustedCode));
    }
}

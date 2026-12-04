//! The Stage 0 Adaptive Compiler: it lowers a gate to a verified bytecode module
//! and lowers an AIR `plan` to the runtime's composition-change plan.
//!
//! AIR is a declarative DSL with no executable logic, so the only computation it
//! carries is an **assertion** — a gate (`when`) or a contract — a single typed
//! comparison over a port ([`docs/05-adaptive-ir.md`]). Stage 0 lowers the
//! **gate** to an [`adaptive_vm::Module`] that returns a `Bool`
//! ([`docs/06-adaptive-compiler.md`]). The module decides whether a Capability
//! runs; it never carries the Capability's execution logic.
//!
//! The compiler also lowers a `plan extend` to the runtime's resolved
//! composition-change plan ([`lower_plan`]), resolving Capability identities and
//! aliases through the [`PlanResolver`] seam the Registry fills (#75). The
//! pipeline entry point [`compile_plan`] validates the plan document against the
//! base Workspace it extends before lowering it, so the plan's aliases resolve
//! fail-closed against the base ([`docs/05-adaptive-ir.md`]).
//!
//! The comparison is expressed with the existing instruction set — no instruction
//! is added for Stage 0 — and the compiler verifies every module it emits before
//! returning it, so an unverifiable plan is a failure, not a warning. A `String`
//! comparison and an ordering comparison over a `Bool` are rejected rather than
//! lowered.
//!
//! [`docs/05-adaptive-ir.md`]: ../../../docs/05-adaptive-ir.md
//! [`docs/06-adaptive-compiler.md`]: ../../../docs/06-adaptive-compiler.md

mod plan;

use core::fmt;

use adaptive_ir::{Assertion, Comparator, Literal};
use adaptive_vm::{
    AbiDeclaration, Instruction, Module, RUNTIME_ABI, ValueType, VerificationError, VerifiedModule,
    verify,
};

pub use plan::{PlanCompileError, PlanLowerError, PlanResolver, compile_plan, lower_plan};

/// A reason a gate could not be lowered to a bytecode module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileError {
    /// The comparison is over a `String` port, which Stage 0 has no instruction
    /// for.
    UnsupportedType {
        /// The unsupported comparison type.
        ty: ValueType,
    },
    /// The comparator is an ordering (`<`, `<=`, `>`, `>=`) over a `Bool` port,
    /// which has no meaning.
    UnorderedComparison {
        /// The comparator that has no meaning for the type.
        comparator: Comparator,
        /// The type the comparator was applied to.
        ty: ValueType,
    },
    /// The generated module failed verification. This is a compiler bug, reported
    /// rather than run.
    Verification {
        /// The verification problems found.
        errors: Vec<VerificationError>,
    },
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedType { ty } => {
                write!(f, "a gate over {ty} cannot be lowered at Stage 0")
            }
            Self::UnorderedComparison { comparator, ty } => {
                write!(f, "comparator {comparator:?} has no meaning for {ty}")
            }
            Self::Verification { errors } => {
                write!(f, "the generated module failed verification: {errors:?}")
            }
        }
    }
}

impl std::error::Error for CompileError {}

/// A gate lowered to a bytecode module that returns a `Bool`.
///
/// The module takes one parameter, the port value, and returns whether the gate
/// holds. It is verified when it is built, so [`CompiledGate::verified`] cannot
/// fail.
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledGate {
    module: Module,
}

impl CompiledGate {
    /// The lowered module.
    #[must_use]
    pub fn module(&self) -> &Module {
        &self.module
    }

    /// The lowered module as a verified module.
    #[must_use]
    pub fn verified(&self) -> VerifiedModule<'_> {
        verify(&self.module).expect("a compiled gate is verified before it is returned")
    }
}

/// Lowers one AIR gate assertion into a verified bytecode module.
///
/// The module's single parameter is the port value; its result is a `Bool`. The
/// parameter's type is the literal's type, because an assertion compares the port
/// and the literal at one type.
///
/// # Errors
///
/// Returns a [`CompileError`] when the comparison is over a `String`, when an
/// ordering comparator is applied to a `Bool`, or when the generated module
/// unexpectedly fails verification.
pub fn compile_gate(assertion: &Assertion) -> Result<CompiledGate, CompileError> {
    let ty = literal_type(&assertion.value);
    let code = lower(assertion, ty)?;
    let module = Module {
        abi: AbiDeclaration::new(RUNTIME_ABI, RUNTIME_ABI, RUNTIME_ABI),
        param_count: 1,
        result: Some(ValueType::Bool),
        locals: vec![ty],
        code,
    };
    match verify(&module) {
        Ok(_) => Ok(CompiledGate { module }),
        Err(errors) => Err(CompileError::Verification { errors }),
    }
}

/// The scalar type a literal carries.
fn literal_type(value: &Literal) -> ValueType {
    match value {
        Literal::Int(_) => ValueType::Int,
        Literal::Float(_) => ValueType::Float,
        Literal::Bool(_) => ValueType::Bool,
        Literal::String(_) => ValueType::String,
    }
}

/// The instruction that pushes a literal.
fn push_literal(value: &Literal) -> Instruction {
    match value {
        Literal::Int(value) => Instruction::PushInt(*value),
        Literal::Float(value) => Instruction::PushFloat(*value),
        Literal::Bool(value) => Instruction::PushBool(*value),
        Literal::String(value) => Instruction::PushString(value.clone()),
    }
}

/// Lowers an assertion at `ty` to the instruction stream.
fn lower(assertion: &Assertion, ty: ValueType) -> Result<Vec<Instruction>, CompileError> {
    match ty {
        ValueType::Int => Ok(lower_scalar(
            assertion,
            Instruction::LtInt,
            Instruction::EqInt,
        )),
        ValueType::Float => Ok(lower_scalar(
            assertion,
            Instruction::LtFloat,
            Instruction::EqFloat,
        )),
        ValueType::Bool => lower_bool(assertion),
        ValueType::String => Err(CompileError::UnsupportedType { ty }),
    }
}

/// Lowers a comparison over an ordered scalar (`Int` or `Float`).
///
/// `lt` and `eq` are the type's less-than and equality instructions. The missing
/// comparators are derived from them with branches, so no instruction is added:
/// `!=` inverts `==`, `<=` is `lt` then `eq` on the false path, and `>` and `>=`
/// swap the operands.
fn lower_scalar(assertion: &Assertion, lt: Instruction, eq: Instruction) -> Vec<Instruction> {
    let literal = push_literal(&assertion.value);
    match assertion.comparator {
        Comparator::Eq => vec![Instruction::LoadLocal(0), literal, eq, Instruction::Return],
        Comparator::Lt => vec![Instruction::LoadLocal(0), literal, lt, Instruction::Return],
        Comparator::Ne => vec![
            Instruction::LoadLocal(0),
            literal,
            eq,
            Instruction::JumpIfFalse(6),
            Instruction::PushBool(false),
            Instruction::Jump(7),
            Instruction::PushBool(true),
            Instruction::Return,
        ],
        Comparator::Le => vec![
            Instruction::LoadLocal(0),
            literal.clone(),
            lt.clone(),
            Instruction::JumpIfFalse(6),
            Instruction::PushBool(true),
            Instruction::Jump(9),
            Instruction::LoadLocal(0),
            literal,
            eq,
            Instruction::Return,
        ],
        Comparator::Gt => vec![literal, Instruction::LoadLocal(0), lt, Instruction::Return],
        Comparator::Ge => vec![
            literal.clone(),
            Instruction::LoadLocal(0),
            lt,
            Instruction::JumpIfFalse(6),
            Instruction::PushBool(true),
            Instruction::Jump(9),
            literal,
            Instruction::LoadLocal(0),
            eq,
            Instruction::Return,
        ],
    }
}

/// Lowers a comparison over a `Bool`.
///
/// Only equality and inequality have meaning. There is no boolean equality
/// instruction, so the result is selected by a branch: if the port is `true` the
/// result is the literal, otherwise it is the literal's negation (for `==`), and
/// the two are swapped for `!=`.
fn lower_bool(assertion: &Assertion) -> Result<Vec<Instruction>, CompileError> {
    let Literal::Bool(value) = &assertion.value else {
        return Err(CompileError::UnsupportedType {
            ty: ValueType::Bool,
        });
    };
    let value = *value;
    let code = match assertion.comparator {
        Comparator::Eq => vec![
            Instruction::LoadLocal(0),
            Instruction::JumpIfFalse(4),
            Instruction::PushBool(value),
            Instruction::Jump(5),
            Instruction::PushBool(!value),
            Instruction::Return,
        ],
        Comparator::Ne => vec![
            Instruction::LoadLocal(0),
            Instruction::JumpIfFalse(4),
            Instruction::PushBool(!value),
            Instruction::Jump(5),
            Instruction::PushBool(value),
            Instruction::Return,
        ],
        Comparator::Lt | Comparator::Le | Comparator::Gt | Comparator::Ge => {
            return Err(CompileError::UnorderedComparison {
                comparator: assertion.comparator,
                ty: ValueType::Bool,
            });
        }
    };
    Ok(code)
}

#[cfg(test)]
mod tests {
    use adaptive_ir::{Assertion, Comparator, Literal, PortRef};
    use adaptive_vm::{CallContext, RUNTIME_ABI, Value, ValueType};

    use super::{CompileError, compile_gate};

    fn assertion(comparator: Comparator, value: Literal) -> Assertion {
        Assertion {
            port: PortRef::new("reader", "value"),
            comparator,
            value,
        }
    }

    fn invoke(assertion: &Assertion, argument: Value) -> Value {
        let gate = compile_gate(assertion).expect("gate lowers");
        let result = gate
            .verified()
            .invoke(RUNTIME_ABI, &CallContext::default(), &[argument])
            .expect("gate runs");
        result.expect("a gate returns a value")
    }

    #[test]
    fn the_gate_module_takes_one_parameter_and_returns_bool() {
        let gate = compile_gate(&assertion(Comparator::Eq, Literal::Int(0))).expect("lowers");
        let module = gate.module();
        assert_eq!(module.params(), &[ValueType::Int]);
        assert_eq!(module.result, Some(ValueType::Bool));
    }

    #[test]
    fn int_equality_lowers_and_runs() {
        let gate = assertion(Comparator::Eq, Literal::Int(0));
        assert_eq!(invoke(&gate, Value::Int(0)), Value::Bool(true));
        assert_eq!(invoke(&gate, Value::Int(1)), Value::Bool(false));
    }

    #[test]
    fn int_inequality_inverts_equality() {
        let gate = assertion(Comparator::Ne, Literal::Int(0));
        assert_eq!(invoke(&gate, Value::Int(0)), Value::Bool(false));
        assert_eq!(invoke(&gate, Value::Int(1)), Value::Bool(true));
    }

    #[test]
    fn int_ordering_comparators_agree_with_the_comparison() {
        let cases = [
            (Comparator::Lt, 1, 2, true),
            (Comparator::Lt, 2, 2, false),
            (Comparator::Le, 2, 2, true),
            (Comparator::Le, 3, 2, false),
            (Comparator::Gt, 3, 2, true),
            (Comparator::Gt, 2, 2, false),
            (Comparator::Ge, 2, 2, true),
            (Comparator::Ge, 1, 2, false),
        ];
        for (comparator, port, literal, expected) in cases {
            let gate = assertion(comparator, Literal::Int(literal));
            assert_eq!(
                invoke(&gate, Value::Int(port)),
                Value::Bool(expected),
                "port {port} {comparator:?} {literal}"
            );
        }
    }

    #[test]
    fn float_comparisons_lower_and_run() {
        let gate = assertion(Comparator::Lt, Literal::Float(1.5));
        assert_eq!(invoke(&gate, Value::Float(1.0)), Value::Bool(true));
        assert_eq!(invoke(&gate, Value::Float(2.0)), Value::Bool(false));

        let gate = assertion(Comparator::Ge, Literal::Float(1.5));
        assert_eq!(invoke(&gate, Value::Float(1.5)), Value::Bool(true));
        assert_eq!(invoke(&gate, Value::Float(1.0)), Value::Bool(false));
    }

    #[test]
    fn bool_equality_lowers_and_runs() {
        let gate = assertion(Comparator::Eq, Literal::Bool(true));
        assert_eq!(invoke(&gate, Value::Bool(true)), Value::Bool(true));
        assert_eq!(invoke(&gate, Value::Bool(false)), Value::Bool(false));

        let gate = assertion(Comparator::Eq, Literal::Bool(false));
        assert_eq!(invoke(&gate, Value::Bool(false)), Value::Bool(true));
        assert_eq!(invoke(&gate, Value::Bool(true)), Value::Bool(false));
    }

    #[test]
    fn bool_inequality_lowers_and_runs() {
        let gate = assertion(Comparator::Ne, Literal::Bool(true));
        assert_eq!(invoke(&gate, Value::Bool(true)), Value::Bool(false));
        assert_eq!(invoke(&gate, Value::Bool(false)), Value::Bool(true));
    }

    #[test]
    fn an_ordering_over_bool_is_rejected() {
        let gate = assertion(Comparator::Lt, Literal::Bool(true));
        assert_eq!(
            compile_gate(&gate),
            Err(CompileError::UnorderedComparison {
                comparator: Comparator::Lt,
                ty: ValueType::Bool,
            })
        );
    }

    #[test]
    fn a_string_comparison_is_rejected() {
        let gate = assertion(Comparator::Eq, Literal::String("x".into()));
        assert_eq!(
            compile_gate(&gate),
            Err(CompileError::UnsupportedType {
                ty: ValueType::String,
            })
        );
    }
}

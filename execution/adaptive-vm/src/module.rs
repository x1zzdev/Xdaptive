//! The bytecode module: its ABI declaration, signature and instruction stream.

use crate::abi::AbiDeclaration;
use crate::instruction::Instruction;
use crate::value::ValueType;

/// A compiled Stage 0 bytecode module.
///
/// The first `param_count` local slots are the parameters the caller provides;
/// the remaining slots are internal locals, initialised to their type's default
/// before the module stores into them. The verifier checks that `param_count`
/// does not exceed the number of declared locals.
#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    /// The module's ABI declaration.
    pub abi: AbiDeclaration,
    /// The number of leading local slots that are parameters.
    pub param_count: u32,
    /// The declared result type, or `None` when the module returns nothing.
    pub result: Option<ValueType>,
    /// The types of every local slot, parameters first.
    pub locals: Vec<ValueType>,
    /// The instruction stream.
    pub code: Vec<Instruction>,
}

impl Module {
    /// The parameter types, the leading slice of the locals.
    #[must_use]
    pub fn params(&self) -> &[ValueType] {
        let count = (self.param_count as usize).min(self.locals.len());
        &self.locals[..count]
    }
}

#[cfg(test)]
mod tests {
    use super::Module;
    use crate::abi::{AbiDeclaration, AbiVersion};
    use crate::instruction::Instruction;
    use crate::value::ValueType;

    fn abi() -> AbiDeclaration {
        AbiDeclaration::new(
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
        )
    }

    #[test]
    fn params_are_the_leading_locals() {
        let module = Module {
            abi: abi(),
            param_count: 2,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int, ValueType::Float, ValueType::Bool],
            code: vec![Instruction::Return],
        };
        assert_eq!(module.params(), &[ValueType::Int, ValueType::Float]);
    }

    #[test]
    fn params_do_not_panic_when_the_count_exceeds_the_locals() {
        let module = Module {
            abi: abi(),
            param_count: 5,
            result: None,
            locals: vec![ValueType::Int],
            code: vec![Instruction::Return],
        };
        assert_eq!(module.params(), &[ValueType::Int]);
    }
}

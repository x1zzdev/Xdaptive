//! The Stage 0 typed stack instruction set.
//!
//! The set is deliberately small and scalar (`docs/06-adaptive-compiler.md`);
//! branches use absolute instruction indices and the entry runs with an empty
//! stack, so parameters are read through [`Instruction::LoadLocal`].

/// One instruction of the Stage 0 bytecode.
#[derive(Clone, Debug, PartialEq)]
pub enum Instruction {
    /// Push a signed integer literal.
    PushInt(i64),
    /// Push a float literal.
    PushFloat(f64),
    /// Push a boolean literal.
    PushBool(bool),
    /// Push a string literal.
    PushString(String),
    /// Pop two `Int`s and push their sum.
    AddInt,
    /// Pop two `Int`s and push their difference.
    SubInt,
    /// Pop two `Int`s and push their product.
    MulInt,
    /// Pop two `Int`s and push their quotient. Division by zero is a runtime
    /// error.
    DivInt,
    /// Pop two `Float`s and push their sum.
    AddFloat,
    /// Pop two `Float`s and push their difference.
    SubFloat,
    /// Pop two `Float`s and push their product.
    MulFloat,
    /// Pop two `Float`s and push their quotient.
    DivFloat,
    /// Pop two `Int`s and push whether they are equal.
    EqInt,
    /// Pop two `Int`s and push whether the first is less than the second.
    LtInt,
    /// Pop two `Float`s and push whether they are equal.
    EqFloat,
    /// Pop two `Float`s and push whether the first is less than the second.
    LtFloat,
    /// Discard the top of the stack.
    Pop,
    /// Duplicate the top of the stack.
    Dup,
    /// Push the value of the local slot.
    LoadLocal(u32),
    /// Pop the top of the stack into the local slot.
    StoreLocal(u32),
    /// Jump to an absolute instruction index.
    Jump(u32),
    /// Pop a `Bool` and jump to an absolute instruction index when it is false.
    JumpIfFalse(u32),
    /// End the module and return the value on the stack.
    Return,
}

impl Instruction {
    /// The lower-case mnemonic used by the canonical disassembly.
    #[must_use]
    pub const fn mnemonic(&self) -> &'static str {
        match self {
            Self::PushInt(_) => "push_int",
            Self::PushFloat(_) => "push_float",
            Self::PushBool(_) => "push_bool",
            Self::PushString(_) => "push_string",
            Self::AddInt => "add_int",
            Self::SubInt => "sub_int",
            Self::MulInt => "mul_int",
            Self::DivInt => "div_int",
            Self::AddFloat => "add_float",
            Self::SubFloat => "sub_float",
            Self::MulFloat => "mul_float",
            Self::DivFloat => "div_float",
            Self::EqInt => "eq_int",
            Self::LtInt => "lt_int",
            Self::EqFloat => "eq_float",
            Self::LtFloat => "lt_float",
            Self::Pop => "pop",
            Self::Dup => "dup",
            Self::LoadLocal(_) => "load_local",
            Self::StoreLocal(_) => "store_local",
            Self::Jump(_) => "jump",
            Self::JumpIfFalse(_) => "jump_if_false",
            Self::Return => "return",
        }
    }

    /// The canonical textual operand, or `None` for an operand-less instruction.
    ///
    /// Floats and strings use the shortest round-tripping form (`{:?}`) so the
    /// disassembly is stable across runs.
    #[must_use]
    pub fn operand(&self) -> Option<String> {
        match self {
            Self::PushInt(value) => Some(value.to_string()),
            Self::PushFloat(value) => Some(format!("{value:?}")),
            Self::PushBool(value) => Some(value.to_string()),
            Self::PushString(value) => Some(format!("{value:?}")),
            Self::LoadLocal(slot)
            | Self::StoreLocal(slot)
            | Self::Jump(slot)
            | Self::JumpIfFalse(slot) => Some(slot.to_string()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Instruction;

    #[test]
    fn mnemonics_are_lower_case_and_stable() {
        assert_eq!(Instruction::AddInt.mnemonic(), "add_int");
        assert_eq!(Instruction::LoadLocal(3).mnemonic(), "load_local");
        assert_eq!(Instruction::JumpIfFalse(9).mnemonic(), "jump_if_false");
    }

    #[test]
    fn operands_are_canonical() {
        assert_eq!(Instruction::PushInt(-7).operand().as_deref(), Some("-7"));
        assert_eq!(
            Instruction::PushFloat(1.5).operand().as_deref(),
            Some("1.5")
        );
        assert_eq!(
            Instruction::PushBool(true).operand().as_deref(),
            Some("true")
        );
        assert_eq!(
            Instruction::PushString("a\nb".into()).operand().as_deref(),
            Some("\"a\\nb\"")
        );
        assert_eq!(Instruction::Return.operand(), None);
    }
}

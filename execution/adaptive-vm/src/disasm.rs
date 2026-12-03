//! The canonical disassembly: a stable textual form of a module.
//!
//! Golden tests compare this form (`docs/06-adaptive-compiler.md`), so it MUST
//! NOT change without a version bump of the bytecode schema.

use std::fmt::Write as _;

use crate::module::Module;

/// Renders a module as one line per instruction.
///
/// Each line is a fixed-width, zero-padded instruction index, the lower-case
/// mnemonic and, when the instruction has one, its operand.
#[must_use]
pub fn disassemble(module: &Module) -> String {
    let mut out = String::new();
    for (index, instruction) in module.code.iter().enumerate() {
        let _ = write!(out, "{index:04} {}", instruction.mnemonic());
        if let Some(operand) = instruction.operand() {
            let _ = write!(out, " {operand}");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::disassemble;
    use crate::abi::{AbiDeclaration, AbiVersion};
    use crate::instruction::Instruction;
    use crate::module::Module;
    use crate::value::ValueType;

    #[test]
    fn the_disassembly_is_canonical() {
        let module = Module {
            abi: AbiDeclaration::new(
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
            ),
            param_count: 1,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int],
            code: vec![
                Instruction::LoadLocal(0),
                Instruction::PushInt(2),
                Instruction::AddInt,
                Instruction::Return,
            ],
        };
        let expected = "\
0000 load_local 0
0001 push_int 2
0002 add_int
0003 return
";
        assert_eq!(disassemble(&module), expected);
    }
}

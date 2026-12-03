//! The static verifier: it rejects invalid bytecode before it runs.
//!
//! The verifier is the trusted computing base (`docs/06-adaptive-compiler.md`),
//! so it is small and total: it checks every local index and branch target, the
//! abstract stack type at every reachable instruction, that merging paths agree,
//! and that every live path ends at `return` with the declared result type.

use core::fmt;
use std::collections::VecDeque;

use crate::instruction::Instruction;
use crate::module::Module;
use crate::value::ValueType;

/// The fixed ceiling the abstract stack may not exceed.
pub const MAX_STACK_DEPTH: usize = 64;

/// A problem found while verifying a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationError {
    /// The module has no instructions.
    EmptyModule,
    /// `param_count` names more parameters than there are locals.
    ParamCountOutOfRange {
        /// The declared parameter count.
        param_count: u32,
        /// The number of declared locals.
        locals: usize,
    },
    /// An instruction names a local slot the module does not declare.
    LocalOutOfRange {
        /// The instruction index.
        at: usize,
        /// The local slot the instruction names.
        local: u32,
    },
    /// An instruction jumps to an index that is not an instruction.
    BranchTargetOutOfRange {
        /// The instruction index.
        at: usize,
        /// The target the instruction names.
        target: u32,
    },
    /// An instruction pops from an empty stack.
    StackUnderflow {
        /// The instruction index.
        at: usize,
    },
    /// The abstract stack exceeds [`MAX_STACK_DEPTH`].
    StackOverflow {
        /// The instruction index.
        at: usize,
    },
    /// An operand has the wrong type.
    TypeMismatch {
        /// The instruction index.
        at: usize,
        /// The type the instruction requires.
        expected: ValueType,
        /// The type it found.
        found: ValueType,
    },
    /// Two paths reach one instruction with different stack shapes.
    StackStateMismatch {
        /// The instruction index the paths merge at.
        at: usize,
        /// The stack shape the first path established.
        expected: Vec<ValueType>,
        /// The stack shape the merging path arrived with.
        found: Vec<ValueType>,
    },
    /// A live path reaches the end of the code without returning.
    MissingReturn {
        /// The last instruction on the path.
        at: usize,
    },
    /// The stack at `return` does not match the declared result type.
    ResultMismatch {
        /// The instruction index of the `return`.
        at: usize,
        /// The declared result type, or `None` for no result.
        expected: Option<ValueType>,
        /// The stack the module returns with.
        found: Vec<ValueType>,
    },
}

impl fmt::Display for VerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyModule => f.write_str("the module has no instructions"),
            Self::ParamCountOutOfRange {
                param_count,
                locals,
            } => write!(
                f,
                "parameter count {param_count} exceeds the {locals} declared locals"
            ),
            Self::LocalOutOfRange { at, local } => {
                write!(f, "instruction {at} names undeclared local {local}")
            }
            Self::BranchTargetOutOfRange { at, target } => {
                write!(f, "instruction {at} jumps to invalid target {target}")
            }
            Self::StackUnderflow { at } => write!(f, "instruction {at} pops an empty stack"),
            Self::StackOverflow { at } => write!(f, "instruction {at} overflows the stack"),
            Self::TypeMismatch {
                at,
                expected,
                found,
            } => write!(f, "instruction {at} expected {expected}, found {found}"),
            Self::StackStateMismatch { at, .. } => {
                write!(f, "paths merging at instruction {at} disagree on the stack")
            }
            Self::MissingReturn { at } => {
                write!(f, "the path through instruction {at} does not return")
            }
            Self::ResultMismatch { at, .. } => {
                write!(
                    f,
                    "the stack at instruction {at} does not match the result type"
                )
            }
        }
    }
}

impl std::error::Error for VerificationError {}

/// A module that passed verification.
///
/// The only way to build one is [`verify`], so a value of this type carries the
/// proof that its code is well-typed; [`VerifiedModule::invoke`] relies on it.
#[derive(Debug)]
pub struct VerifiedModule<'a> {
    pub(crate) module: &'a Module,
}

impl<'a> VerifiedModule<'a> {
    /// The verified module.
    #[must_use]
    pub fn module(&self) -> &'a Module {
        self.module
    }
}

/// Verifies a module, returning every problem found.
///
/// An empty error list means the module may run: every instruction is valid,
/// the stack is balanced and well-typed on every live path, and each path
/// returns the declared result type.
pub fn verify(module: &Module) -> Result<VerifiedModule<'_>, Vec<VerificationError>> {
    let mut errors = Vec::new();
    if module.code.is_empty() {
        errors.push(VerificationError::EmptyModule);
        return Err(errors);
    }
    check_structure(module, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    analyze(module, &mut errors);
    if errors.is_empty() {
        Ok(VerifiedModule { module })
    } else {
        Err(errors)
    }
}

/// Checks local indices and branch targets for every instruction.
fn check_structure(module: &Module, errors: &mut Vec<VerificationError>) {
    if module.param_count as usize > module.locals.len() {
        errors.push(VerificationError::ParamCountOutOfRange {
            param_count: module.param_count,
            locals: module.locals.len(),
        });
    }
    for (index, instruction) in module.code.iter().enumerate() {
        match instruction {
            Instruction::LoadLocal(slot) | Instruction::StoreLocal(slot)
                if *slot as usize >= module.locals.len() =>
            {
                errors.push(VerificationError::LocalOutOfRange {
                    at: index,
                    local: *slot,
                });
            }
            Instruction::Jump(target) | Instruction::JumpIfFalse(target)
                if *target as usize >= module.code.len() =>
            {
                errors.push(VerificationError::BranchTargetOutOfRange {
                    at: index,
                    target: *target,
                });
            }
            _ => {}
        }
    }
}

/// The abstract interpretation over the stack of value types.
fn analyze(module: &Module, errors: &mut Vec<VerificationError>) {
    let len = module.code.len();
    let mut stacks: Vec<Option<Vec<ValueType>>> = vec![None; len];
    stacks[0] = Some(Vec::new());
    let mut queue = VecDeque::new();
    queue.push_back(0usize);

    while let Some(index) = queue.pop_front() {
        let mut stack = stacks[index].clone().expect("queued only once set");
        let instruction = &module.code[index];
        let mut successors: Vec<usize> = Vec::new();
        let mut terminal = false;

        let sound = match instruction {
            Instruction::PushInt(_) => push(&mut stack, ValueType::Int),
            Instruction::PushFloat(_) => push(&mut stack, ValueType::Float),
            Instruction::PushBool(_) => push(&mut stack, ValueType::Bool),
            Instruction::PushString(_) => push(&mut stack, ValueType::String),
            Instruction::AddInt
            | Instruction::SubInt
            | Instruction::MulInt
            | Instruction::DivInt => {
                binary(&mut stack, ValueType::Int, ValueType::Int, index, errors)
            }
            Instruction::AddFloat
            | Instruction::SubFloat
            | Instruction::MulFloat
            | Instruction::DivFloat => binary(
                &mut stack,
                ValueType::Float,
                ValueType::Float,
                index,
                errors,
            ),
            Instruction::EqInt | Instruction::LtInt => {
                binary(&mut stack, ValueType::Int, ValueType::Bool, index, errors)
            }
            Instruction::EqFloat | Instruction::LtFloat => {
                binary(&mut stack, ValueType::Float, ValueType::Bool, index, errors)
            }
            Instruction::Pop => match stack.pop() {
                Some(_) => true,
                None => {
                    errors.push(VerificationError::StackUnderflow { at: index });
                    false
                }
            },
            Instruction::Dup => match stack.last() {
                Some(ty) => {
                    stack.push(*ty);
                    true
                }
                None => {
                    errors.push(VerificationError::StackUnderflow { at: index });
                    false
                }
            },
            Instruction::LoadLocal(slot) => {
                push(&mut stack, module.locals[*slot as usize]);
                true
            }
            Instruction::StoreLocal(slot) => {
                let expected = module.locals[*slot as usize];
                pop_expect(&mut stack, expected, index, errors)
            }
            Instruction::Jump(target) => {
                successors.push(*target as usize);
                true
            }
            Instruction::JumpIfFalse(target) => {
                let sound = pop_expect(&mut stack, ValueType::Bool, index, errors);
                if sound {
                    successors.push(*target as usize);
                    successors.push(index + 1);
                }
                sound
            }
            Instruction::Return => {
                terminal = true;
                let expected = module.result.map_or_else(Vec::new, |ty| vec![ty]);
                if stack == expected {
                    true
                } else {
                    errors.push(VerificationError::ResultMismatch {
                        at: index,
                        expected: module.result,
                        found: stack.clone(),
                    });
                    false
                }
            }
        };

        if !sound {
            return;
        }
        if stack.len() > MAX_STACK_DEPTH {
            errors.push(VerificationError::StackOverflow { at: index });
            return;
        }
        if terminal {
            continue;
        }
        if successors.is_empty() {
            successors.push(index + 1);
        }
        for successor in successors {
            if successor >= len {
                errors.push(VerificationError::MissingReturn { at: index });
                return;
            }
            match &stacks[successor] {
                None => {
                    stacks[successor] = Some(stack.clone());
                    queue.push_back(successor);
                }
                Some(existing) if existing != &stack => {
                    errors.push(VerificationError::StackStateMismatch {
                        at: successor,
                        expected: existing.clone(),
                        found: stack.clone(),
                    });
                    return;
                }
                Some(_) => {}
            }
        }
    }
}

/// Pushes a value of `ty`.
fn push(stack: &mut Vec<ValueType>, ty: ValueType) -> bool {
    stack.push(ty);
    true
}

/// Pops one value and checks it against `expected`.
fn pop_expect(
    stack: &mut Vec<ValueType>,
    expected: ValueType,
    at: usize,
    errors: &mut Vec<VerificationError>,
) -> bool {
    match stack.pop() {
        None => {
            errors.push(VerificationError::StackUnderflow { at });
            false
        }
        Some(found) if found != expected => {
            errors.push(VerificationError::TypeMismatch {
                at,
                expected,
                found,
            });
            false
        }
        Some(_) => true,
    }
}

/// Pops two operands of `operand` type and pushes a `result`.
fn binary(
    stack: &mut Vec<ValueType>,
    operand: ValueType,
    result: ValueType,
    at: usize,
    errors: &mut Vec<VerificationError>,
) -> bool {
    if stack.len() < 2 {
        errors.push(VerificationError::StackUnderflow { at });
        return false;
    }
    let second = stack.pop().expect("checked length");
    let first = stack.pop().expect("checked length");
    if first != operand {
        errors.push(VerificationError::TypeMismatch {
            at,
            expected: operand,
            found: first,
        });
        return false;
    }
    if second != operand {
        errors.push(VerificationError::TypeMismatch {
            at,
            expected: operand,
            found: second,
        });
        return false;
    }
    stack.push(result);
    true
}

#[cfg(test)]
mod tests {
    use super::{VerificationError, verify};
    use crate::abi::{AbiDeclaration, AbiVersion};
    use crate::instruction::Instruction;
    use crate::module::Module;
    use crate::value::ValueType;

    fn abi() -> AbiDeclaration {
        AbiDeclaration::new(
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
        )
    }

    fn module(result: Option<ValueType>, locals: Vec<ValueType>, code: Vec<Instruction>) -> Module {
        Module {
            abi: abi(),
            param_count: 0,
            result,
            locals,
            code,
        }
    }

    #[test]
    fn a_well_typed_module_verifies() {
        let code = vec![
            Instruction::PushInt(2),
            Instruction::PushInt(3),
            Instruction::AddInt,
            Instruction::PushInt(4),
            Instruction::MulInt,
            Instruction::Return,
        ];
        assert!(verify(&module(Some(ValueType::Int), vec![], code)).is_ok());
    }

    #[test]
    fn an_empty_module_is_rejected() {
        let module = module(None, vec![], vec![]);
        let result = verify(&module);
        assert_eq!(result.unwrap_err(), vec![VerificationError::EmptyModule]);
    }

    #[test]
    fn an_undeclared_local_is_rejected() {
        let code = vec![Instruction::LoadLocal(0), Instruction::Return];
        let errors = verify(&module(Some(ValueType::Int), vec![], code)).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::LocalOutOfRange { at: 0, local: 0 }]
        );
    }

    #[test]
    fn an_out_of_range_branch_target_is_rejected() {
        let code = vec![Instruction::Jump(5)];
        let errors = verify(&module(None, vec![], code)).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::BranchTargetOutOfRange { at: 0, target: 5 }]
        );
    }

    #[test]
    fn a_parameter_count_larger_than_the_locals_is_rejected() {
        let mut module = module(None, vec![ValueType::Int], vec![Instruction::Return]);
        module.param_count = 2;
        let errors = verify(&module).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::ParamCountOutOfRange {
                param_count: 2,
                locals: 1,
            }]
        );
    }

    #[test]
    fn a_stack_underflow_is_rejected() {
        let code = vec![Instruction::AddInt, Instruction::Return];
        let errors = verify(&module(Some(ValueType::Int), vec![], code)).unwrap_err();
        assert_eq!(errors, vec![VerificationError::StackUnderflow { at: 0 }]);
    }

    #[test]
    fn a_type_mismatch_is_rejected() {
        let code = vec![
            Instruction::PushInt(1),
            Instruction::PushFloat(1.0),
            Instruction::AddInt,
            Instruction::Return,
        ];
        let errors = verify(&module(Some(ValueType::Int), vec![], code)).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::TypeMismatch {
                at: 2,
                expected: ValueType::Int,
                found: ValueType::Float,
            }]
        );
    }

    #[test]
    fn disagreeing_merging_paths_are_rejected() {
        let code = vec![
            Instruction::PushBool(true),
            Instruction::JumpIfFalse(5),
            Instruction::PushInt(1),
            Instruction::PushInt(2),
            Instruction::Jump(6),
            Instruction::PushInt(1),
            Instruction::Return,
        ];
        let errors = verify(&module(Some(ValueType::Int), vec![], code)).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::StackStateMismatch {
                at: 6,
                expected: vec![ValueType::Int],
                found: vec![ValueType::Int, ValueType::Int],
            }]
        );
    }

    #[test]
    fn a_path_without_a_return_is_rejected() {
        let code = vec![Instruction::PushInt(1)];
        let errors = verify(&module(Some(ValueType::Int), vec![], code)).unwrap_err();
        assert_eq!(errors, vec![VerificationError::MissingReturn { at: 0 }]);
    }

    #[test]
    fn a_result_type_mismatch_is_rejected() {
        let code = vec![Instruction::PushFloat(1.0), Instruction::Return];
        let errors = verify(&module(Some(ValueType::Int), vec![], code)).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::ResultMismatch {
                at: 1,
                expected: Some(ValueType::Int),
                found: vec![ValueType::Float],
            }]
        );
    }

    #[test]
    fn a_unit_module_must_return_with_an_empty_stack() {
        let code = vec![Instruction::PushInt(1), Instruction::Return];
        let errors = verify(&module(None, vec![], code)).unwrap_err();
        assert_eq!(
            errors,
            vec![VerificationError::ResultMismatch {
                at: 1,
                expected: None,
                found: vec![ValueType::Int],
            }]
        );
    }
}

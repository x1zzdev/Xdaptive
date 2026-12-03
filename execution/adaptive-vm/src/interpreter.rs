//! The Stage 0 in-process interpreter behind the ABI call boundary.
//!
//! [`VerifiedModule::invoke`] validates the ABI declaration, the arguments and
//! the result, and runs the module under an instruction budget. Stage 0 runs
//! only trusted, self-written code (`docs/07-execution-model.md`, RFC 0002).

use crate::abi::{AbiVersion, CallContext, CallError};
use crate::instruction::Instruction;
use crate::module::Module;
use crate::value::{Value, ValueType};
use crate::verifier::VerifiedModule;

impl VerifiedModule<'_> {
    /// Calls the module through the ABI and returns its result.
    ///
    /// The declaration is checked against `runtime`; the arguments are checked
    /// against the parameter list; the module runs under `context`'s
    /// instruction budget; and the result is checked against the declared type.
    ///
    /// # Errors
    ///
    /// Returns a [`CallError`] when the ABI is incompatible, the arguments do
    /// not match the parameters, the budget is exceeded, a runtime fault occurs
    /// (for example integer division by zero), or the result type is violated.
    pub fn invoke(
        &self,
        runtime: AbiVersion,
        context: &CallContext,
        args: &[Value],
    ) -> Result<Option<Value>, CallError> {
        let module = self.module;
        if !module.abi.is_compatible(runtime) {
            return Err(CallError::AbiIncompatible {
                declared: module.abi,
                runtime,
            });
        }

        let params = module.params();
        if args.len() != params.len() {
            return Err(CallError::ArgumentCount {
                expected: params.len(),
                found: args.len(),
            });
        }
        for (index, (argument, expected)) in args.iter().zip(params).enumerate() {
            let found = argument.value_type();
            if found != *expected {
                return Err(CallError::ArgumentType {
                    index,
                    expected: *expected,
                    found,
                });
            }
        }

        let mut locals: Vec<Value> = args.to_vec();
        for ty in &module.locals[params.len()..] {
            locals.push(Value::default_of(*ty));
        }

        let mut stack: Vec<Value> = Vec::new();
        let mut pc: usize = 0;
        let mut steps: u64 = 0;
        loop {
            if steps >= context.instruction_budget {
                return Err(CallError::BudgetExceeded {
                    limit: context.instruction_budget,
                });
            }
            steps += 1;
            match &module.code[pc] {
                Instruction::PushInt(value) => stack.push(Value::Int(*value)),
                Instruction::PushFloat(value) => stack.push(Value::Float(*value)),
                Instruction::PushBool(value) => stack.push(Value::Bool(*value)),
                Instruction::PushString(value) => stack.push(Value::String(value.clone())),
                Instruction::AddInt => {
                    let (a, b) = pop_ints(&mut stack)?;
                    stack.push(Value::Int(a.wrapping_add(b)));
                }
                Instruction::SubInt => {
                    let (a, b) = pop_ints(&mut stack)?;
                    stack.push(Value::Int(a.wrapping_sub(b)));
                }
                Instruction::MulInt => {
                    let (a, b) = pop_ints(&mut stack)?;
                    stack.push(Value::Int(a.wrapping_mul(b)));
                }
                Instruction::DivInt => {
                    let (a, b) = pop_ints(&mut stack)?;
                    if b == 0 {
                        return Err(CallError::DivisionByZero);
                    }
                    stack.push(Value::Int(a.wrapping_div(b)));
                }
                Instruction::AddFloat => {
                    let (a, b) = pop_floats(&mut stack)?;
                    stack.push(Value::Float(a + b));
                }
                Instruction::SubFloat => {
                    let (a, b) = pop_floats(&mut stack)?;
                    stack.push(Value::Float(a - b));
                }
                Instruction::MulFloat => {
                    let (a, b) = pop_floats(&mut stack)?;
                    stack.push(Value::Float(a * b));
                }
                Instruction::DivFloat => {
                    let (a, b) = pop_floats(&mut stack)?;
                    stack.push(Value::Float(a / b));
                }
                Instruction::EqInt => {
                    let (a, b) = pop_ints(&mut stack)?;
                    stack.push(Value::Bool(a == b));
                }
                Instruction::LtInt => {
                    let (a, b) = pop_ints(&mut stack)?;
                    stack.push(Value::Bool(a < b));
                }
                Instruction::EqFloat => {
                    let (a, b) = pop_floats(&mut stack)?;
                    stack.push(Value::Bool(a == b));
                }
                Instruction::LtFloat => {
                    let (a, b) = pop_floats(&mut stack)?;
                    stack.push(Value::Bool(a < b));
                }
                Instruction::Pop => {
                    stack.pop().ok_or(CallError::StackUnderflow)?;
                }
                Instruction::Dup => {
                    let top = stack.last().cloned().ok_or(CallError::StackUnderflow)?;
                    stack.push(top);
                }
                Instruction::LoadLocal(slot) => stack.push(locals[*slot as usize].clone()),
                Instruction::StoreLocal(slot) => {
                    let value = stack.pop().ok_or(CallError::StackUnderflow)?;
                    locals[*slot as usize] = value;
                }
                Instruction::Jump(target) => {
                    pc = *target as usize;
                    continue;
                }
                Instruction::JumpIfFalse(target) => {
                    let condition = pop_bool(&mut stack)?;
                    if !condition {
                        pc = *target as usize;
                        continue;
                    }
                }
                Instruction::Return => return finish(module, stack),
            }
            pc += 1;
        }
    }
}

/// Checks the stack against the declared result type and returns it.
fn finish(module: &Module, mut stack: Vec<Value>) -> Result<Option<Value>, CallError> {
    match module.result {
        Some(expected) => match stack.pop() {
            Some(value) if value.value_type() == expected && stack.is_empty() => Ok(Some(value)),
            Some(value) => Err(CallError::ReturnType {
                expected: Some(expected),
                found: value.value_type(),
            }),
            None => Err(CallError::StackUnderflow),
        },
        None => {
            if stack.is_empty() {
                Ok(None)
            } else {
                let found = stack.last().expect("checked non-empty").value_type();
                Err(CallError::ReturnType {
                    expected: None,
                    found,
                })
            }
        }
    }
}

fn pop_int(stack: &mut Vec<Value>) -> Result<i64, CallError> {
    match stack.pop() {
        Some(Value::Int(value)) => Ok(value),
        Some(other) => Err(CallError::TypeViolation {
            expected: ValueType::Int,
            found: other.value_type(),
        }),
        None => Err(CallError::StackUnderflow),
    }
}

fn pop_ints(stack: &mut Vec<Value>) -> Result<(i64, i64), CallError> {
    let second = pop_int(stack)?;
    let first = pop_int(stack)?;
    Ok((first, second))
}

fn pop_float(stack: &mut Vec<Value>) -> Result<f64, CallError> {
    match stack.pop() {
        Some(Value::Float(value)) => Ok(value),
        Some(other) => Err(CallError::TypeViolation {
            expected: ValueType::Float,
            found: other.value_type(),
        }),
        None => Err(CallError::StackUnderflow),
    }
}

fn pop_floats(stack: &mut Vec<Value>) -> Result<(f64, f64), CallError> {
    let second = pop_float(stack)?;
    let first = pop_float(stack)?;
    Ok((first, second))
}

fn pop_bool(stack: &mut Vec<Value>) -> Result<bool, CallError> {
    match stack.pop() {
        Some(Value::Bool(value)) => Ok(value),
        Some(other) => Err(CallError::TypeViolation {
            expected: ValueType::Bool,
            found: other.value_type(),
        }),
        None => Err(CallError::StackUnderflow),
    }
}

#[cfg(test)]
mod tests {
    use crate::abi::{AbiDeclaration, AbiVersion, CallContext, CallError, RUNTIME_ABI};
    use crate::instruction::Instruction;
    use crate::module::Module;
    use crate::value::{Value, ValueType};
    use crate::verify;

    fn abi() -> AbiDeclaration {
        AbiDeclaration::new(
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
        )
    }

    fn run(result: Option<ValueType>, locals: Vec<ValueType>, code: Vec<Instruction>) -> Module {
        Module {
            abi: abi(),
            param_count: 0,
            result,
            locals,
            code,
        }
    }

    fn invoke(module: &Module, args: &[Value]) -> Result<Option<Value>, CallError> {
        verify(module).expect("module should verify").invoke(
            RUNTIME_ABI,
            &CallContext::default(),
            args,
        )
    }

    #[test]
    fn arithmetic_runs_left_to_right() {
        let code = vec![
            Instruction::PushInt(2),
            Instruction::PushInt(3),
            Instruction::AddInt,
            Instruction::PushInt(4),
            Instruction::MulInt,
            Instruction::Return,
        ];
        let module = run(Some(ValueType::Int), vec![], code);
        assert_eq!(invoke(&module, &[]), Ok(Some(Value::Int(20))));
    }

    #[test]
    fn a_parameter_is_read_through_a_local() {
        let module = Module {
            abi: abi(),
            param_count: 1,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int],
            code: vec![Instruction::LoadLocal(0), Instruction::Return],
        };
        assert_eq!(invoke(&module, &[Value::Int(7)]), Ok(Some(Value::Int(7))));
    }

    #[test]
    fn a_branch_selects_the_taken_path() {
        let module = Module {
            abi: abi(),
            param_count: 1,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int],
            code: vec![
                Instruction::LoadLocal(0),
                Instruction::PushInt(0),
                Instruction::LtInt,
                Instruction::JumpIfFalse(6),
                Instruction::PushInt(-1),
                Instruction::Jump(7),
                Instruction::PushInt(1),
                Instruction::Return,
            ],
        };
        assert_eq!(invoke(&module, &[Value::Int(5)]), Ok(Some(Value::Int(1))));
        assert_eq!(invoke(&module, &[Value::Int(-5)]), Ok(Some(Value::Int(-1))));
    }

    #[test]
    fn integer_division_by_zero_is_an_error() {
        let code = vec![
            Instruction::PushInt(1),
            Instruction::PushInt(0),
            Instruction::DivInt,
            Instruction::Return,
        ];
        let module = run(Some(ValueType::Int), vec![], code);
        assert_eq!(invoke(&module, &[]), Err(CallError::DivisionByZero));
    }

    #[test]
    fn a_wrong_argument_count_is_rejected() {
        let module = Module {
            abi: abi(),
            param_count: 1,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int],
            code: vec![Instruction::LoadLocal(0), Instruction::Return],
        };
        assert_eq!(
            invoke(&module, &[]),
            Err(CallError::ArgumentCount {
                expected: 1,
                found: 0,
            })
        );
    }

    #[test]
    fn a_wrong_argument_type_is_rejected() {
        let module = Module {
            abi: abi(),
            param_count: 1,
            result: Some(ValueType::Int),
            locals: vec![ValueType::Int],
            code: vec![Instruction::LoadLocal(0), Instruction::Return],
        };
        assert_eq!(
            invoke(&module, &[Value::Bool(true)]),
            Err(CallError::ArgumentType {
                index: 0,
                expected: ValueType::Int,
                found: ValueType::Bool,
            })
        );
    }

    #[test]
    fn an_incompatible_abi_is_rejected() {
        let module = run(None, vec![], vec![Instruction::Return]);
        let verified = verify(&module).expect("module should verify");
        let runtime = AbiVersion::new(2, 0);
        assert_eq!(
            verified.invoke(runtime, &CallContext::default(), &[]),
            Err(CallError::AbiIncompatible {
                declared: abi(),
                runtime,
            })
        );
    }

    #[test]
    fn an_infinite_loop_exceeds_the_budget() {
        let module = run(None, vec![], vec![Instruction::Jump(0)]);
        let verified = verify(&module).expect("module should verify");
        let context = CallContext::new(16);
        assert_eq!(
            verified.invoke(RUNTIME_ABI, &context, &[]),
            Err(CallError::BudgetExceeded { limit: 16 })
        );
    }
}

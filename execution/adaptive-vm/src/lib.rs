//! The Stage 0 bytecode VM and module ABI skeleton.
//!
//! The Adaptive Compiler lowers AIR to typed bytecode
//! (`docs/06-adaptive-compiler.md`), and this crate is the minimal execution
//! side of that contract:
//!
//! - a small, typed stack instruction set ([`Instruction`]);
//! - a static [`verify`] pass that rejects invalid bytecode before it runs;
//! - a canonical [`disassemble`] form for golden tests;
//! - a module ABI with an explicit version and a [`VerifiedModule::invoke`]
//!   call/return path that validates the declaration, the arguments and the
//!   result.
//!
//! Stage 0 runs in-process and only trusted, self-written code
//! ([RFC 0002](../../docs/rfc/0002-stage0-execution-contract.md)); this crate
//! does not claim process isolation or a VM sandbox. Table, tensor, nominal and
//! handle-backed values arrive with the ABI wire format (RFC 0005).

mod abi;
mod disasm;
mod instruction;
mod interpreter;
mod module;
mod value;
mod verifier;

pub use abi::{
    AbiDeclaration, AbiRange, AbiVersion, CallContext, CallError, DEFAULT_INSTRUCTION_BUDGET,
    RUNTIME_ABI,
};
pub use disasm::disassemble;
pub use instruction::Instruction;
pub use module::Module;
pub use value::{Value, ValueType};
pub use verifier::{MAX_STACK_DEPTH, VerificationError, VerifiedModule, verify};

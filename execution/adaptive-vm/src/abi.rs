//! The module ABI skeleton: versioning, the call context and call errors.
//!
//! A module declares its ABI requirement and supported range; the runtime
//! validates the declaration before a call (`docs/06-adaptive-compiler.md`,
//! RFC 0002). Stage 0 passes only the scalar values defined by
//! [`crate::Value`]; large-data handles, the trace context and the asynchronous
//! result handle arrive with the ABI wire format (RFC 0005).

use core::fmt;

use crate::value::ValueType;

/// An ABI version, `major.minor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AbiVersion {
    /// The major version. A different major is incompatible by default.
    pub major: u32,
    /// The minor version. Compatibility follows the declared range.
    pub minor: u32,
}

impl AbiVersion {
    /// Creates an ABI version from its parts.
    #[must_use]
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
}

impl fmt::Display for AbiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// The inclusive ABI version range a module supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbiRange {
    /// The oldest supported version.
    pub min: AbiVersion,
    /// The newest supported version.
    pub max: AbiVersion,
}

/// A module's ABI declaration: what it requires and the range it supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbiDeclaration {
    /// The exact version the module was built against.
    pub required: AbiVersion,
    /// The range of runtime versions the module accepts.
    pub supported: AbiRange,
}

impl AbiDeclaration {
    /// Creates a declaration.
    #[must_use]
    pub const fn new(required: AbiVersion, min: AbiVersion, max: AbiVersion) -> Self {
        Self {
            required,
            supported: AbiRange { min, max },
        }
    }

    /// Whether the declaration accepts `runtime`.
    ///
    /// A different major is incompatible by default. Within the same major, the
    /// runtime minor MUST be at least the required minor and inside the
    /// supported range.
    #[must_use]
    pub fn is_compatible(&self, runtime: AbiVersion) -> bool {
        self.required.major == runtime.major
            && self.supported.min.major == runtime.major
            && self.supported.max.major == runtime.major
            && self.required.minor <= runtime.minor
            && self.supported.min.minor <= runtime.minor
            && runtime.minor <= self.supported.max.minor
    }
}

/// The ABI version this Stage 0 runtime implements.
pub const RUNTIME_ABI: AbiVersion = AbiVersion::new(1, 0);

/// The default instruction budget for a call.
pub const DEFAULT_INSTRUCTION_BUDGET: u64 = 1_000_000;

/// Per-call limits and context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallContext {
    /// The maximum number of instructions the call may execute.
    pub instruction_budget: u64,
}

impl CallContext {
    /// Creates a context with an explicit instruction budget.
    #[must_use]
    pub const fn new(instruction_budget: u64) -> Self {
        Self { instruction_budget }
    }
}

impl Default for CallContext {
    fn default() -> Self {
        Self::new(DEFAULT_INSTRUCTION_BUDGET)
    }
}

/// A reason a module call was rejected or failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The module's ABI declaration does not accept the runtime's version.
    AbiIncompatible {
        /// The declaration the module carries.
        declared: AbiDeclaration,
        /// The runtime's ABI version.
        runtime: AbiVersion,
    },
    /// The number of arguments does not match the parameter list.
    ArgumentCount {
        /// The number of parameters the module declares.
        expected: usize,
        /// The number of arguments the caller passed.
        found: usize,
    },
    /// An argument's type does not match its parameter.
    ArgumentType {
        /// The zero-based argument position.
        index: usize,
        /// The declared parameter type.
        expected: ValueType,
        /// The type of the argument passed.
        found: ValueType,
    },
    /// The returned value does not match the declared result type.
    ReturnType {
        /// The declared result type, or `None` when the module returns nothing.
        expected: Option<ValueType>,
        /// The type of the value the module produced.
        found: ValueType,
    },
    /// The verified module violated its own type contract at runtime.
    TypeViolation {
        /// The type the instruction required.
        expected: ValueType,
        /// The type it found.
        found: ValueType,
    },
    /// The stack underflowed at runtime.
    StackUnderflow,
    /// An integer division by zero was attempted.
    DivisionByZero,
    /// The call exceeded its instruction budget.
    BudgetExceeded {
        /// The budget the call was given.
        limit: u64,
    },
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AbiIncompatible { declared, runtime } => write!(
                f,
                "module requires ABI {} and supports {}..{}, runtime is {}",
                declared.required, declared.supported.min, declared.supported.max, runtime
            ),
            Self::ArgumentCount { expected, found } => {
                write!(f, "expected {expected} arguments, found {found}")
            }
            Self::ArgumentType {
                index,
                expected,
                found,
            } => write!(f, "argument {index} expected {expected}, found {found}"),
            Self::ReturnType { expected, found } => match expected {
                Some(expected) => write!(f, "expected result {expected}, found {found}"),
                None => write!(f, "expected no result, found {found}"),
            },
            Self::TypeViolation { expected, found } => {
                write!(f, "type violation: expected {expected}, found {found}")
            }
            Self::StackUnderflow => f.write_str("stack underflow"),
            Self::DivisionByZero => f.write_str("integer division by zero"),
            Self::BudgetExceeded { limit } => {
                write!(f, "instruction budget {limit} exceeded")
            }
        }
    }
}

impl std::error::Error for CallError {}

#[cfg(test)]
mod tests {
    use super::{AbiDeclaration, AbiVersion, RUNTIME_ABI};

    #[test]
    fn the_runtime_abi_accepts_a_matching_declaration() {
        let declaration = AbiDeclaration::new(
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 2),
        );
        assert!(declaration.is_compatible(RUNTIME_ABI));
    }

    #[test]
    fn a_different_major_is_incompatible() {
        let declaration = AbiDeclaration::new(
            AbiVersion::new(2, 0),
            AbiVersion::new(2, 0),
            AbiVersion::new(2, 0),
        );
        assert!(!declaration.is_compatible(RUNTIME_ABI));
    }

    #[test]
    fn a_minor_outside_the_supported_range_is_incompatible() {
        let declaration = AbiDeclaration::new(
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
        );
        assert!(!declaration.is_compatible(AbiVersion::new(1, 1)));
    }

    #[test]
    fn a_runtime_below_the_required_minor_is_incompatible() {
        let declaration = AbiDeclaration::new(
            AbiVersion::new(1, 3),
            AbiVersion::new(1, 3),
            AbiVersion::new(1, 5),
        );
        assert!(!declaration.is_compatible(AbiVersion::new(1, 2)));
    }
}

//! The scalar values and types the Stage 0 VM computes over.
//!
//! The scalar vocabulary mirrors AIR's base types (`docs/05-adaptive-ir.md`).
//! Table, tensor, nominal and handle-backed types arrive with the ABI wire
//! format (RFC 0005) and are not part of the scalar skeleton.

use core::fmt;

/// A scalar value type carried by bytecode.
///
/// The verifier enforces these types structurally, so a verified module cannot
/// violate the scalar type contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueType {
    /// A signed 64-bit integer.
    Int,
    /// An IEEE 754 double-precision float.
    Float,
    /// A boolean.
    Bool,
    /// A UTF-8 string.
    String,
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Bool => "Bool",
            Self::String => "String",
        };
        f.write_str(name)
    }
}

/// A runtime value on the VM stack.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A signed 64-bit integer.
    Int(i64),
    /// An IEEE 754 double-precision float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A UTF-8 string.
    String(String),
}

impl Value {
    /// Returns the type of the value.
    #[must_use]
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Int(_) => ValueType::Int,
            Self::Float(_) => ValueType::Float,
            Self::Bool(_) => ValueType::Bool,
            Self::String(_) => ValueType::String,
        }
    }

    /// Returns the default value of `ty`, used to initialise non-parameter
    /// locals before the module stores into them.
    #[must_use]
    pub fn default_of(ty: ValueType) -> Self {
        match ty {
            ValueType::Int => Self::Int(0),
            ValueType::Float => Self::Float(0.0),
            ValueType::Bool => Self::Bool(false),
            ValueType::String => Self::String(String::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, ValueType};

    #[test]
    fn value_type_reports_the_scalar_type() {
        assert_eq!(Value::Int(1).value_type(), ValueType::Int);
        assert_eq!(Value::Float(1.0).value_type(), ValueType::Float);
        assert_eq!(Value::Bool(true).value_type(), ValueType::Bool);
        assert_eq!(Value::String("x".into()).value_type(), ValueType::String);
    }

    #[test]
    fn default_of_matches_the_declared_type() {
        assert_eq!(Value::default_of(ValueType::Int), Value::Int(0));
        assert_eq!(Value::default_of(ValueType::Float), Value::Float(0.0));
        assert_eq!(Value::default_of(ValueType::Bool), Value::Bool(false));
        assert_eq!(
            Value::default_of(ValueType::String),
            Value::String(String::new())
        );
    }

    #[test]
    fn display_uses_the_air_type_names() {
        assert_eq!(ValueType::Int.to_string(), "Int");
        assert_eq!(ValueType::String.to_string(), "String");
    }
}

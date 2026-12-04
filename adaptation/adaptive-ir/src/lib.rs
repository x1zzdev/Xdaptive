//! The Adaptive IR (AIR): AST, parser and validator skeleton.
//!
//! AIR is the representation in which software composition and change are
//! expressed, verified and executed (`docs/05-adaptive-ir.md`). This crate is
//! the Stage 0 syntax layer frozen by
//! [RFC 0003](../../docs/rfc/0003-air-grammar-and-type-system.md): the abstract
//! syntax tree, a recursive-descent parser for the frozen grammar, and the
//! validation checks that need no registry. Type, dependency, permission and
//! resource resolution against a registry are later stages; the parser and the
//! validator are the seams they attach to.

mod ast;
mod parser;
mod validator;

pub use ast::{
    Assertion, BodyItem, CapabilityDecl, CapabilityId, Comparator, Connection, Declaration,
    Document, Field, FileAccess, FilePermission, InterfaceDecl, Literal, MigrationDecl,
    NetDirection, NetworkPermission, Number, Panel, Passing, Permission, PlanDecl, PlanItem,
    PortRef, QualifiedName, ReplaceDecl, Resource, ResourceName, SchemaVersion, Setting, TypeDecl,
    TypeRef, Unit, WorkspaceDecl, WorkspaceItem,
};
pub use parser::{ParseError, parse};
pub use validator::{
    CapabilityFacts, ValidationError, validate, validate_plan_against_base,
    validate_plan_with_base, validate_with,
};

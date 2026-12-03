//! The Adaptive IR (AIR): AST, parser and validator skeleton.
//!
//! AIR is the representation in which software composition and change are
//! expressed, verified and executed (`docs/05-adaptive-ir.md`). This crate is
//! the Stage 0 syntax layer frozen by
//! [RFC 0003](../../docs/rfc/0003-air-grammar-and-type-system.md): the abstract
//! syntax tree and a recursive-descent parser for the frozen grammar. Type,
//! dependency, permission and resource resolution against a registry are later
//! stages; the parser is the seam they attach to.

mod ast;
mod parser;

pub use ast::{
    Assertion, BodyItem, CapabilityDecl, CapabilityId, Comparator, Connection, Declaration,
    Document, Field, FileAccess, FilePermission, InterfaceDecl, Literal, MigrationDecl,
    NetDirection, NetworkPermission, Number, Panel, Passing, Permission, PlanDecl, PlanItem,
    PortRef, QualifiedName, ReplaceDecl, Resource, ResourceName, SchemaVersion, Setting, TypeDecl,
    TypeRef, Unit, WorkspaceDecl, WorkspaceItem,
};
pub use parser::{ParseError, parse};

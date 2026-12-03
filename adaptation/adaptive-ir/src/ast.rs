//! The AIR abstract syntax tree.
//!
//! The nodes mirror the Stage 0 grammar frozen by
//! [RFC 0003](../../../docs/rfc/0003-air-grammar-and-type-system.md); the owning
//! document is `docs/05-adaptive-ir.md`. The parser produces this tree and the
//! validator consumes it. Each node corresponds to one production, so the
//! parser, the type checker and the bytecode verifier share one shape.

use core::fmt;

/// The AIR schema version, `major.minor` (RFC 0003 §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaVersion {
    /// The major version. A major the compiler does not know is rejected.
    pub major: u32,
    /// The minor version. A minor newer than the compiler accepts is rejected.
    pub minor: u32,
}

impl SchemaVersion {
    /// Creates a schema version from its parts.
    #[must_use]
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
}

/// A whole AIR document: a schema version and one declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The schema version the document declares.
    pub schema: SchemaVersion,
    /// The workspace or plan the document declares.
    pub declaration: Declaration,
}

/// The top-level declaration of an AIR document.
#[derive(Clone, Debug, PartialEq)]
pub enum Declaration {
    /// A new task environment.
    Workspace(WorkspaceDecl),
    /// A change to an existing workspace.
    Plan(PlanDecl),
}

/// A Capability ID, dotted like `csv.reader` (RFC 0003 §2).
///
/// It is the identity AIR binds to and is distinct from a [`QualifiedName`],
/// which namespaces a type with `::`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityId(Vec<String>);

impl CapabilityId {
    /// Creates a Capability ID from its `.`-separated segments.
    #[must_use]
    pub fn new(segments: Vec<String>) -> Self {
        Self(segments)
    }

    /// The segments, root first.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.0
    }
}

impl fmt::Display for CapabilityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("."))
    }
}

/// A `::`-qualified name, for example `csv::Row` (RFC 0003 §2).
///
/// Base types (`Int`, `Float`, …) are global and written as a single segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualifiedName(Vec<String>);

impl QualifiedName {
    /// Creates a name from its `::`-separated segments.
    #[must_use]
    pub fn new(segments: Vec<String>) -> Self {
        Self(segments)
    }

    /// The segments, root first.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.0
    }
}

impl fmt::Display for QualifiedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("::"))
    }
}

/// A reference to a Capability port, `alias.port`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortRef {
    /// The Capability alias, for example `reader`.
    pub alias: String,
    /// The port name, for example `rows`.
    pub port: String,
}

impl PortRef {
    /// Creates a port reference.
    #[must_use]
    pub fn new(alias: impl Into<String>, port: impl Into<String>) -> Self {
        Self {
            alias: alias.into(),
            port: port.into(),
        }
    }
}

/// A scalar literal: the only values a setting or an assertion carries.
#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    /// A string literal.
    String(String),
    /// A signed integer literal.
    Int(i64),
    /// An IEEE 754 double-precision float literal.
    Float(f64),
    /// A boolean literal.
    Bool(bool),
}

/// A numeric literal, for a resource amount.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    /// A signed integer.
    Int(i64),
    /// An IEEE 754 double-precision float.
    Float(f64),
}

/// The comparator of a typed assertion (RFC 0003 §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparator {
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
}

/// The data-passing mode of a connection (RFC 0003 §5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Passing {
    /// Small data, passed by value. This is the default when `by` is omitted.
    #[default]
    Value,
    /// Shared data, passed by reference.
    Reference,
    /// Large data, streamed.
    Streaming,
}

/// A Capability bound to an alias (the `capability` production).
#[derive(Clone, Debug, PartialEq)]
pub struct CapabilityDecl {
    /// The Capability ID from the registry, for example `csv.reader`.
    pub capability: CapabilityId,
    /// The alias used to refer to the Capability, for example `reader`.
    pub alias: String,
    /// The settings and contracts declared in the body, in order.
    pub body: Vec<BodyItem>,
    /// The gate that decides whether the Capability runs, if declared.
    pub gate: Option<Assertion>,
}

impl CapabilityDecl {
    /// Creates a Capability declaration with no body and no gate.
    #[must_use]
    pub fn new(capability: CapabilityId, alias: impl Into<String>) -> Self {
        Self {
            capability,
            alias: alias.into(),
            body: Vec::new(),
            gate: None,
        }
    }
}

/// One clause of a Capability body (RFC 0003 §7).
#[derive(Clone, Debug, PartialEq)]
pub enum BodyItem {
    /// A scalar configuration setting.
    Setting(Setting),
    /// A precondition, `requires`.
    Requires(Assertion),
    /// A postcondition, `ensures`.
    Ensures(Assertion),
}

/// A scalar configuration setting, `name = literal`.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// The setting name.
    pub name: String,
    /// The setting value.
    pub value: Literal,
}

/// A typed, structural comparison over a port (a gate or a contract).
#[derive(Clone, Debug, PartialEq)]
pub struct Assertion {
    /// The port the assertion reads.
    pub port: PortRef,
    /// The comparator applied to the port value and the literal.
    pub comparator: Comparator,
    /// The literal the port value is compared against.
    pub value: Literal,
}

/// A data-flow edge from one Capability's output to another's input.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    /// The producing port.
    pub from: PortRef,
    /// The consuming port.
    pub to: PortRef,
    /// How data crosses the edge.
    pub passing: Passing,
}

impl Connection {
    /// Creates a connection that passes by value.
    #[must_use]
    pub fn new(from: PortRef, to: PortRef) -> Self {
        Self {
            from,
            to,
            passing: Passing::Value,
        }
    }
}

/// The `interface` block: the panels a workspace declares (RFC 0003 §3).
#[derive(Clone, Debug, PartialEq)]
pub struct InterfaceDecl {
    /// The panels, in declaration order.
    pub panels: Vec<Panel>,
}

/// One panel and the Capabilities it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The panel name.
    pub name: String,
    /// The Capability aliases the panel shows.
    pub capabilities: Vec<String>,
}

/// A declared permission (RFC 0003 §6).
#[derive(Clone, Debug, PartialEq)]
pub enum Permission {
    /// A file permission.
    File(FilePermission),
    /// A network permission.
    Network(NetworkPermission),
}

/// A file permission: an access mode and an optional path scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePermission {
    /// The access mode.
    pub access: FileAccess,
    /// The optional path scope.
    pub scope: Option<String>,
}

/// A network permission: a direction and an optional destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkPermission {
    /// The direction of the traffic.
    pub direction: NetDirection,
    /// The optional destination.
    pub destination: Option<String>,
}

/// The access mode of a file permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAccess {
    /// Read access.
    Read,
    /// Write access.
    Write,
    /// Create access.
    Create,
    /// Delete access.
    Delete,
}

/// The direction of a network permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetDirection {
    /// Incoming.
    In,
    /// Outgoing.
    Out,
    /// Both.
    InOut,
}

/// A declared resource requirement (RFC 0003 §6).
#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    /// The resource the amount applies to.
    pub name: ResourceName,
    /// The amount.
    pub amount: Number,
    /// The unit of the amount, if declared.
    pub unit: Option<Unit>,
}

/// The resources a composition may declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceName {
    /// CPU time.
    Cpu,
    /// Memory.
    Memory,
    /// GPU time or memory.
    Gpu,
    /// Power.
    Power,
}

/// The unit of a resource amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Milliseconds.
    Milliseconds,
    /// Seconds.
    Seconds,
    /// Megabytes.
    Megabytes,
    /// Gigabytes.
    Gigabytes,
    /// A percentage.
    Percent,
    /// Watts.
    Watts,
}

/// A named type declaration (RFC 0003 §4).
#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    /// The type name, `::`-qualified.
    pub name: QualifiedName,
    /// Whether structural compatibility is opted into.
    pub structural: bool,
    /// The fields, in declaration order.
    pub fields: Vec<Field>,
}

/// A field of a named type.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The field name.
    pub name: String,
    /// Whether the field itself may be omitted (`name?: T`).
    pub optional: bool,
    /// The field type.
    pub ty: TypeRef,
    /// The default value, if declared.
    pub default: Option<Literal>,
}

/// A reference to a type (RFC 0003 §4).
#[derive(Clone, Debug, PartialEq)]
pub enum TypeRef {
    /// A built-in optional value type, `Option<T>`.
    Option(Box<TypeRef>),
    /// A named type, base or user-defined.
    Named(QualifiedName),
}

/// A new task environment (the `workspace` declaration).
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceDecl {
    /// The workspace name.
    pub name: String,
    /// The declared items, in source order.
    pub items: Vec<WorkspaceItem>,
}

impl WorkspaceDecl {
    /// Creates an empty workspace declaration.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            items: Vec::new(),
        }
    }

    /// The Capability declarations, in order.
    pub fn capabilities(&self) -> impl Iterator<Item = &CapabilityDecl> {
        self.items.iter().filter_map(|item| match item {
            WorkspaceItem::Capability(capability) => Some(capability),
            _ => None,
        })
    }
}

/// An item inside a workspace declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum WorkspaceItem {
    /// The goal of the task.
    Goal(String),
    /// A named type declaration.
    Type(TypeDecl),
    /// A Capability binding.
    Capability(CapabilityDecl),
    /// A data-flow connection.
    Connect(Connection),
    /// An interface block.
    Interface(InterfaceDecl),
    /// A declared permission.
    Permission(Permission),
    /// A declared resource requirement.
    Resource(Resource),
}

/// A change to an existing workspace (the `plan extend` declaration).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanDecl {
    /// The name of the workspace the plan extends.
    pub base: String,
    /// The declared items, in source order.
    pub items: Vec<PlanItem>,
}

impl PlanDecl {
    /// Creates an empty plan that extends `base`.
    #[must_use]
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            base: base.into(),
            items: Vec::new(),
        }
    }

    /// The added Capability declarations, in order.
    pub fn additions(&self) -> impl Iterator<Item = &CapabilityDecl> {
        self.items.iter().filter_map(|item| match item {
            PlanItem::Add(capability) => Some(capability),
            _ => None,
        })
    }
}

/// An item inside a plan declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanItem {
    /// The goal of the task.
    Goal(String),
    /// A named type declaration.
    Type(TypeDecl),
    /// A new Capability binding.
    Add(CapabilityDecl),
    /// An implementation swap behind an existing alias.
    Replace(ReplaceDecl),
    /// A data-flow connection.
    Connect(Connection),
    /// An interface block.
    Interface(InterfaceDecl),
    /// A declared permission.
    Permission(Permission),
    /// A declared resource requirement.
    Resource(Resource),
    /// A state-migration declaration.
    Migrate(MigrationDecl),
}

/// A `replace` item: swap the implementation behind an existing alias.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplaceDecl {
    /// The existing alias whose implementation is swapped.
    pub alias: String,
    /// The new Capability ID.
    pub capability: CapabilityId,
    /// The settings and contracts declared in the body, in order.
    pub body: Vec<BodyItem>,
    /// The gate that decides whether the Capability runs, if declared.
    pub gate: Option<Assertion>,
}

/// A `migrate` item: how state carries across a swap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationDecl {
    /// The alias the state migrates from.
    pub from: String,
    /// The alias the state migrates to.
    pub to: String,
    /// Whether the state is re-derived instead of migrated.
    pub by_re_derive: bool,
}

//! The Software Manifest subset the Stage 0 Registry stores.
//!
//! A Manifest declares a software unit and the Capabilities it provides
//! (`docs/04-capability-model.md`, RFC 0004). The Registry's Stage 0 resolution
//! surface needs only the software identity and each provided Capability's
//! Capability ID; the remaining frozen facts — the Capability's Capability
//! version, interface, dependencies, declared permissions, resource
//! requirements, contract, state schema version, adaptation declaration and
//! implementation binding — are modeled here so a Manifest can carry them, and
//! the Registry stores a Manifest as declared. The Registry does not yet read
//! these facts: validating them and judging compatibility is the Resolver's and
//! the Validator's later work.
//!
//! The adaptation declaration carries the highest adaptation level the software
//! supports, its external side-effect declaration (idempotent or compensable)
//! and the safe points at which cancellation is safe (`docs/07-execution-model.md`,
//! RFC 0004 §2, #81, #89, #90). The level is a property of the software unit and
//! the OS MUST NOT attempt a change beyond it.
//!
//! The Capability version and the state schema version are the two
//! **compatibility values** a Capability records where the one compatibility
//! matrix reads them (`docs/04-capability-model.md`, #85): the first is the
//! version of its interface, the second of the state it produces. Their concrete
//! encoding is the wire format's concern (RFC 0004 §6, RFC 0005), so they are
//! carried as declared strings here.
//!
//! The interface's port types, the permissions, the resources and the contract
//! comparisons reuse AIR's frozen vocabulary (RFC 0003 §4, §6) so a Manifest and
//! an AIR binding name the same things. The implementation binding reuses the
//! module ABI declaration (`docs/06-adaptive-compiler.md`, RFC 0004 §3), so the
//! range a Manifest declares is the range the runtime validates.
//!
//! A Capability also declares its **UI extension points** — the named surfaces
//! through which it attaches to the interface layer, each a `panel` or `control`
//! — and its **API/IPC interface**, the `in-process` or `ipc` mode it is called
//! with and an optional endpoint descriptor (RFC 0004 §2, #99,
//! `docs/02-architecture.md`, `docs/05-adaptive-ir.md`). Both are declaration
//! only at Stage 0; the endpoint encoding is the wire format's concern
//! (RFC 0005).
//!
//! [`docs/04-capability-model.md`]: ../../../docs/04-capability-model.md

use adaptive_ir::{CapabilityId, Comparator, Literal, Permission, Resource, TypeRef};
use adaptive_vm::AbiDeclaration;

/// The software identity of a Manifest (RFC 0004 §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoftwareIdentity {
    /// The stable software ID.
    pub id: String,
    /// The human-readable name.
    pub name: String,
    /// The software version.
    pub version: String,
}

impl SoftwareIdentity {
    /// Creates a software identity from its parts.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
        }
    }
}

/// A Capability port: a named input or output with an AIR type (RFC 0004 §2).
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    /// The port name, for example `rows`.
    pub name: String,
    /// The port's AIR type.
    pub ty: TypeRef,
}

impl Port {
    /// Creates a port from its name and AIR type.
    #[must_use]
    pub fn new(name: impl Into<String>, ty: TypeRef) -> Self {
        Self {
            name: name.into(),
            ty,
        }
    }
}

/// The input and output ports of a Capability (RFC 0004 §2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Interface {
    /// The input ports, in declaration order.
    pub inputs: Vec<Port>,
    /// The output ports, in declaration order.
    pub outputs: Vec<Port>,
}

impl Interface {
    /// Creates an interface from its input and output ports.
    #[must_use]
    pub fn new(inputs: Vec<Port>, outputs: Vec<Port>) -> Self {
        Self { inputs, outputs }
    }
}

/// One contract clause: a typed comparison over one of the Capability's own ports
/// (RFC 0004 §2, #18).
///
/// The Stage 3 contract language — which assertions are static and which are
/// runtime — is not yet frozen (RFC 0004, Unresolved questions); this is the
/// declaration shape only. Unlike an AIR binding assertion, a Manifest contract
/// clause names the Capability's own port directly, without an alias.
#[derive(Clone, Debug, PartialEq)]
pub struct ContractClause {
    /// The Capability's own port the clause reads.
    pub port: String,
    /// The comparator applied to the port value and the literal.
    pub comparator: Comparator,
    /// The literal the port value is compared against.
    pub value: Literal,
}

impl ContractClause {
    /// Creates a contract clause from its port, comparator and literal.
    #[must_use]
    pub fn new(port: impl Into<String>, comparator: Comparator, value: Literal) -> Self {
        Self {
            port: port.into(),
            comparator,
            value,
        }
    }
}

/// A Capability's contract: its preconditions and postconditions (RFC 0004 §2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contract {
    /// The preconditions (`requires`), in declaration order.
    pub requires: Vec<ContractClause>,
    /// The postconditions (`ensures`), in declaration order.
    pub ensures: Vec<ContractClause>,
}

impl Contract {
    /// Creates a contract from its preconditions and postconditions.
    #[must_use]
    pub fn new(requires: Vec<ContractClause>, ensures: Vec<ContractClause>) -> Self {
        Self { requires, ensures }
    }
}

/// The highest adaptation level a software unit supports (RFC 0004 §2, #81;
/// `docs/07-execution-model.md`).
///
/// The OS MUST know the range of change a piece of software supports and MUST
/// NOT attempt a change beyond the declared level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdaptationLevel {
    /// Level 1 — interface adaptation: rearrange the user interface to fit the
    /// task.
    Interface,
    /// Level 2 — workflow adaptation: connect existing functionality and change
    /// the execution flow.
    Workflow,
    /// Level 3 — program adaptation: change or extend the program's behaviour.
    Program,
}

/// A Capability's external side-effect declaration (RFC 0004 §2, #81, #89;
/// `docs/07-execution-model.md`).
///
/// A Capability with an external side effect — an API call, a database
/// transaction — is swapped only when the effect is declared as one of these.
/// If neither is declared, the swap is rejected. A declaration that is absent
/// means the Capability declares no external side effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideEffect {
    /// Re-running the effect is safe, so drain and retry is acceptable.
    Idempotent,
    /// A compensating action is declared, so the effect can be undone.
    Compensable,
}

/// A Capability's adaptation declaration (RFC 0004 §2, #81, #89, #90;
/// `docs/07-execution-model.md`).
///
/// Cancellation is cooperative: the runtime issues a cancellation token and the
/// Capability acknowledges at a **safe point it declares**. A safe point is
/// named here; its concrete encoding is the wire format's concern (RFC 0005).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdaptationDeclaration {
    /// The highest adaptation level the software supports.
    pub level: AdaptationLevel,
    /// The external side-effect declaration, when the Capability has one.
    pub side_effect: Option<SideEffect>,
    /// The named safe cancellation points, in declaration order.
    pub safe_points: Vec<String>,
}

impl AdaptationDeclaration {
    /// Creates an adaptation declaration for the given level, with no side
    /// effect and no safe points.
    #[must_use]
    pub fn new(level: AdaptationLevel) -> Self {
        Self {
            level,
            side_effect: None,
            safe_points: Vec::new(),
        }
    }
}

/// The Module binding of a Capability (RFC 0004 §2, §3).
///
/// The ABI range is a property of the binding, not of the Capability's identity:
/// a Capability identity is implementation-language independent (#70), and the
/// same Capability may be implemented by Modules with different ABI ranges.
#[derive(Clone, Debug, PartialEq)]
pub struct ImplementationBinding {
    /// The Module that implements the Capability.
    pub module: String,
    /// The implementation language. This is metadata, not identity (#70).
    pub language: String,
    /// The ABI requirement and support range the runtime validates (#88).
    pub abi: AbiDeclaration,
}

impl ImplementationBinding {
    /// Creates an implementation binding from its Module, language and ABI range.
    #[must_use]
    pub fn new(
        module: impl Into<String>,
        language: impl Into<String>,
        abi: AbiDeclaration,
    ) -> Self {
        Self {
            module: module.into(),
            language: language.into(),
            abi,
        }
    }
}

/// The kind of UI surface a UI extension point exposes (RFC 0004 §2, #99;
/// `docs/05-adaptive-ir.md`, `docs/02-architecture.md`).
///
/// The kind is the closed Stage 0 set: a `panel` region, or a `control` inside
/// one. The interface composition in AIR names the panels; the UI Composition
/// Layer decides which are shown, and the extension point tells it what the
/// Capability can render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiExtensionKind {
    /// A panel region.
    Panel,
    /// A control inside a panel.
    Control,
}

/// A named surface through which a Capability attaches to the interface layer
/// (RFC 0004 §2, #99).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiExtensionPoint {
    /// The Capability-local name of the surface.
    pub name: String,
    /// The kind of UI surface.
    pub kind: UiExtensionKind,
}

impl UiExtensionPoint {
    /// Creates a UI extension point from its name and kind.
    #[must_use]
    pub fn new(name: impl Into<String>, kind: UiExtensionKind) -> Self {
        Self {
            name: name.into(),
            kind,
        }
    }
}

/// How a Capability is called across the API/IPC boundary (RFC 0004 §2, #99).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiIpcMode {
    /// Called directly within the process.
    InProcess,
    /// Called across an IPC boundary.
    Ipc,
}

/// The API/IPC interface of a Capability: how it is called (RFC 0004 §2, #99).
///
/// The transport, protocol and endpoint encoding are not frozen here; they are
/// the wire format's concern (RFC 0004 §6, RFC 0005), so the endpoint is carried
/// as a declared descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiIpcInterface {
    /// How the Capability is called.
    pub mode: ApiIpcMode,
    /// Where the interface is reached, when the mode is `ipc`. Its encoding is
    /// the wire format's concern (RFC 0005).
    pub endpoint: Option<String>,
}

impl ApiIpcInterface {
    /// Creates an API/IPC interface from its mode, with no endpoint.
    #[must_use]
    pub fn new(mode: ApiIpcMode) -> Self {
        Self {
            mode,
            endpoint: None,
        }
    }
}

/// A Capability a Manifest provides (RFC 0004 §2).
///
/// A Capability is declared once, here. AIR binds a Capability by Capability ID
/// and MUST NOT restate its types, permissions or resources (#95).
#[derive(Clone, Debug, PartialEq)]
pub struct ProvidedCapability {
    /// The Capability ID, a qualified name (`csv.reader`).
    pub id: CapabilityId,
    /// What the Capability does.
    pub description: String,
    /// The version of the Capability's interface (RFC 0004 §2, #85). Its
    /// encoding is the wire format's concern (RFC 0005).
    pub version: String,
    /// The Capability's input and output ports.
    pub interface: Interface,
    /// The other Capabilities it depends on.
    pub dependencies: Vec<CapabilityId>,
    /// The fine-grained permissions it declares (#19, #33).
    pub permissions: Vec<Permission>,
    /// The named resource requirements it declares.
    pub resources: Vec<Resource>,
    /// The Capability's contract: preconditions and postconditions (#18).
    pub contract: Contract,
    /// The version of the state the Capability produces (RFC 0004 §2, #85). Its
    /// encoding is the wire format's concern (RFC 0005).
    pub state_schema_version: String,
    /// The adaptation declaration (RFC 0004 §2, #81, #89, #90), when declared.
    ///
    /// A declaration may omit it while the Capability is still inferred or
    /// abstract (#94); the Registry stores the declaration as given and does not
    /// require completeness.
    pub adaptation: Option<AdaptationDeclaration>,
    /// The Module binding, when the Capability is bound to an implementation.
    ///
    /// A declaration may omit the binding while it is still inferred or
    /// abstract (#94); the Registry stores the declaration as given and does not
    /// require completeness.
    pub implementation: Option<ImplementationBinding>,
    /// The named UI surfaces through which the Capability attaches to the
    /// interface layer (RFC 0004 §2, #99). Empty when none are declared.
    pub ui_extension_points: Vec<UiExtensionPoint>,
    /// The API/IPC interface, when declared (RFC 0004 §2, #99).
    ///
    /// A declaration may omit it while the Capability is still inferred or
    /// abstract (#94); the Registry stores the declaration as given and does not
    /// require completeness.
    pub api_interface: Option<ApiIpcInterface>,
}

impl ProvidedCapability {
    /// Creates a provided Capability with its ID and description and no other
    /// declared facts.
    #[must_use]
    pub fn new(id: CapabilityId, description: impl Into<String>) -> Self {
        Self {
            id,
            description: description.into(),
            version: String::new(),
            interface: Interface::default(),
            dependencies: Vec::new(),
            permissions: Vec::new(),
            resources: Vec::new(),
            contract: Contract::default(),
            state_schema_version: String::new(),
            adaptation: None,
            implementation: None,
            ui_extension_points: Vec::new(),
            api_interface: None,
        }
    }
}

/// A Software Manifest: the software it describes and what it provides.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// The software identity.
    pub identity: SoftwareIdentity,
    /// The provided Capabilities, in declaration order.
    pub capabilities: Vec<ProvidedCapability>,
}

impl Manifest {
    /// Creates a Manifest from its identity and provided Capabilities.
    #[must_use]
    pub fn new(identity: SoftwareIdentity, capabilities: Vec<ProvidedCapability>) -> Self {
        Self {
            identity,
            capabilities,
        }
    }
}

#[cfg(test)]
mod tests {
    use adaptive_ir::{
        Comparator, FileAccess, FilePermission, Literal, Number, Permission, QualifiedName,
        Resource, ResourceName, TypeRef, Unit,
    };
    use adaptive_vm::{AbiDeclaration, AbiVersion};

    use super::{
        AdaptationDeclaration, AdaptationLevel, ApiIpcInterface, ApiIpcMode, Contract,
        ContractClause, ImplementationBinding, Interface, Manifest, Port, ProvidedCapability,
        SideEffect, SoftwareIdentity, UiExtensionKind, UiExtensionPoint,
    };

    fn capability_id(id: &str) -> adaptive_ir::CapabilityId {
        adaptive_ir::CapabilityId::new(id.split('.').map(str::to_string).collect())
    }

    fn named_type(name: &str) -> TypeRef {
        TypeRef::Named(QualifiedName::new(vec![name.to_string()]))
    }

    #[test]
    fn a_manifest_carries_the_declared_capability_facts() {
        // RFC 0004 §2: a provided Capability declares its version, interface,
        // dependencies, permissions, resources, contract, state schema version,
        // adaptation declaration and implementation binding.
        let mut capability = ProvidedCapability::new(capability_id("csv.reader"), "reads CSV");
        capability.version = "2.1".to_string();
        capability.interface = Interface::new(
            vec![Port::new("path", named_type("String"))],
            vec![Port::new("rows", named_type("csv::Row"))],
        );
        capability.dependencies = vec![capability_id("io.open")];
        capability.permissions = vec![Permission::File(FilePermission {
            access: FileAccess::Read,
            scope: Some("/data".to_string()),
        })];
        capability.resources = vec![Resource {
            name: ResourceName::Memory,
            amount: Number::Int(64),
            unit: Some(Unit::Megabytes),
        }];
        capability.contract = Contract::new(
            vec![ContractClause::new(
                "path",
                Comparator::Ne,
                Literal::String(String::new()),
            )],
            vec![ContractClause::new("rows", Comparator::Ge, Literal::Int(0))],
        );
        capability.state_schema_version = "1.0".to_string();
        capability.adaptation = Some(AdaptationDeclaration {
            level: AdaptationLevel::Workflow,
            side_effect: Some(SideEffect::Idempotent),
            safe_points: vec!["after-parse".to_string(), "after-write".to_string()],
        });
        capability.implementation = Some(ImplementationBinding::new(
            "csv-reader.wasm",
            "rust",
            AbiDeclaration::new(
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 0),
                AbiVersion::new(1, 2),
            ),
        ));
        capability.ui_extension_points = vec![
            UiExtensionPoint::new("data", UiExtensionKind::Panel),
            UiExtensionPoint::new("status", UiExtensionKind::Control),
        ];
        capability.api_interface = Some(ApiIpcInterface {
            mode: ApiIpcMode::Ipc,
            endpoint: Some("unix:///run/xdaptive/csv.sock".to_string()),
        });

        let manifest = Manifest::new(
            SoftwareIdentity::new("csv", "CSV toolkit", "1.0.0"),
            vec![capability.clone()],
        );

        let stored = &manifest.capabilities[0];
        assert_eq!(stored, &capability);
        assert_eq!(stored.version, "2.1");
        assert_eq!(stored.interface.inputs[0].name, "path");
        assert_eq!(stored.interface.outputs[0].name, "rows");
        assert_eq!(stored.dependencies, vec![capability_id("io.open")]);
        assert_eq!(stored.permissions.len(), 1);
        assert_eq!(stored.resources.len(), 1);
        assert_eq!(stored.contract.requires.len(), 1);
        assert_eq!(stored.contract.ensures.len(), 1);
        assert_eq!(stored.state_schema_version, "1.0");
        let adaptation = stored.adaptation.as_ref().expect("adaptation declared");
        assert_eq!(adaptation.level, AdaptationLevel::Workflow);
        assert_eq!(adaptation.side_effect, Some(SideEffect::Idempotent));
        assert_eq!(
            adaptation.safe_points,
            vec!["after-parse".to_string(), "after-write".to_string()]
        );
        assert_eq!(
            stored
                .implementation
                .as_ref()
                .map(|binding| &binding.module),
            Some(&"csv-reader.wasm".to_string())
        );
        assert_eq!(
            stored.ui_extension_points,
            vec![
                UiExtensionPoint::new("data", UiExtensionKind::Panel),
                UiExtensionPoint::new("status", UiExtensionKind::Control),
            ]
        );
        let api = stored.api_interface.as_ref().expect("interface declared");
        assert_eq!(api.mode, ApiIpcMode::Ipc);
        assert_eq!(
            api.endpoint,
            Some("unix:///run/xdaptive/csv.sock".to_string())
        );
    }

    #[test]
    fn a_minimal_declaration_has_no_other_facts() {
        let capability = ProvidedCapability::new(capability_id("csv.reader"), "reads CSV");

        assert!(capability.version.is_empty());
        assert!(capability.interface.inputs.is_empty());
        assert!(capability.interface.outputs.is_empty());
        assert!(capability.dependencies.is_empty());
        assert!(capability.permissions.is_empty());
        assert!(capability.resources.is_empty());
        assert!(capability.contract.requires.is_empty());
        assert!(capability.contract.ensures.is_empty());
        assert!(capability.state_schema_version.is_empty());
        assert!(capability.adaptation.is_none());
        assert!(capability.implementation.is_none());
        assert!(capability.ui_extension_points.is_empty());
        assert!(capability.api_interface.is_none());
    }

    #[test]
    fn an_adaptation_declaration_starts_with_only_a_level() {
        let adaptation = AdaptationDeclaration::new(AdaptationLevel::Program);

        assert_eq!(adaptation.level, AdaptationLevel::Program);
        assert!(adaptation.side_effect.is_none());
        assert!(adaptation.safe_points.is_empty());
    }

    #[test]
    fn an_api_interface_starts_with_only_a_mode() {
        let interface = ApiIpcInterface::new(ApiIpcMode::InProcess);

        assert_eq!(interface.mode, ApiIpcMode::InProcess);
        assert!(interface.endpoint.is_none());
    }
}

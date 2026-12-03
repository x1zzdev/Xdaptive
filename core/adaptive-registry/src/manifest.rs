//! The Software Manifest subset the Stage 0 Registry indexes.
//!
//! A Manifest declares a software unit and the Capabilities it provides
//! (`docs/04-capability-model.md`, RFC 0004). The Registry's Stage 0 resolution
//! surface needs only the software identity and each provided Capability's
//! Capability ID, so this crate models exactly that. The remaining frozen facts —
//! interface, dependencies, permissions, resources, contract, implementation
//! binding — are added as their owning documents settle them, exactly as
//! `adaptive-core` grows its types.
//!
//! [`docs/04-capability-model.md`]: ../../../docs/04-capability-model.md

use adaptive_ir::CapabilityId;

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

/// A Capability a Manifest provides (RFC 0004 §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvidedCapability {
    /// The Capability ID, a qualified name (`csv.reader`).
    pub id: CapabilityId,
    /// What the Capability does.
    pub description: String,
}

impl ProvidedCapability {
    /// Creates a provided Capability from its ID and description.
    #[must_use]
    pub fn new(id: CapabilityId, description: impl Into<String>) -> Self {
        Self {
            id,
            description: description.into(),
        }
    }
}

/// A Software Manifest: the software it describes and what it provides.
#[derive(Clone, Debug, PartialEq, Eq)]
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

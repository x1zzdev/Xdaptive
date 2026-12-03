//! The Capability Registry: the authority that resolves a Capability ID to a handle.
//!
//! The Registry stores Software Manifests and makes their Capabilities queryable
//! (`docs/04-capability-model.md`). AIR never names the Registry: it references a
//! Capability by its **Capability ID**, and the Registry is the lookup behind that
//! ID ([RFC 0006](../../../docs/rfc/0006-capability-registry-resolution-surface.md)).
//! The Stage 0 resolution surface is exactly that lookup — resolve a Capability ID
//! to its handle, and index each Manifest's provided Capabilities by Capability ID.
//! Registering a Manifest for a software ID that is already registered is a
//! **Manifest update**: the superseding Manifest becomes the software ID's current
//! Manifest and the provided Capability set is re-indexed.
//!
//! The compiler lowers an AIR `plan` through the [`PlanResolver`] seam. A
//! [`Registry`] resolves Capability IDs; the base Workspace's AIR source resolves
//! aliases. [`RegistryResolver`] composes the two, and a plan reaches the runtime
//! carrying handles only.
//!
//! [`PlanResolver`]: adaptive_compiler::PlanResolver
//! [`docs/04-capability-model.md`]: ../../../docs/04-capability-model.md

mod manifest;
mod registry;
mod resolver;

pub use manifest::{
    AdaptationDeclaration, AdaptationLevel, ApiIpcInterface, ApiIpcMode, Contract, ContractClause,
    ImplementationBinding, Interface, Manifest, Port, ProvidedCapability, SideEffect,
    SoftwareIdentity, UiExtensionKind, UiExtensionPoint,
};
pub use registry::Registry;
pub use resolver::RegistryResolver;

//! The manifest-backed Capability Registry.
//!
//! The Registry is the authority for which Capability IDs exist. It indexes each
//! registered Manifest's provided Capabilities by Capability ID and assigns each a
//! handle (`docs/04-capability-model.md`, RFC 0006). It resolves a Capability ID
//! only: an alias is a workspace-local name the Registry never knows.

use std::collections::{HashMap, HashSet};

use adaptive_core::CapabilityId;
use adaptive_ir::CapabilityId as AirCapabilityId;

use crate::manifest::Manifest;

/// The authority that resolves a Capability ID to a handle.
///
/// It indexes each registered Manifest's provided Capabilities by Capability ID
/// and assigns each a handle **sequentially**, in registration order, starting at
/// one; a Capability ID that is already registered keeps its existing handle
/// (`docs/04-capability-model.md`). The handle is local to this registry instance
/// and is **not** a persistent Capability identity — the Capability ID, the
/// qualified name, is.
///
/// Registering a Manifest for a software ID that is already registered is a
/// **Manifest update**: the superseding Manifest becomes that software ID's
/// **current** Manifest and the registry re-indexes its provided Capabilities. A
/// Capability ID the update drops is removed from resolution and its handle is
/// retired, never reused (`docs/04-capability-model.md`, Stage 0 manifest update
/// and re-indexing).
///
/// The handle map is **not persisted**: a registry rebuilt from the same
/// Manifests in the same registration order re-derives the same handles, so the
/// handles are deterministic for an unchanged registration order and MAY differ
/// when the order changes. A lowered plan is therefore valid only against the
/// registry instance that produced it (`docs/04-capability-model.md`, Stage 0
/// handle reload and persistence).
#[derive(Debug, Default)]
pub struct Registry {
    next_handle: u64,
    handles: HashMap<String, CapabilityId>,
    manifests: Vec<Manifest>,
    provided: HashSet<String>,
}

impl Registry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a Manifest and indexes its provided Capabilities.
    ///
    /// A Capability ID already provided keeps its existing handle and a new one
    /// receives the next handle. A Manifest for a software ID that is already
    /// registered **supersedes** the previous one: the superseded Manifest stays in
    /// the registration sequence, but only the current Manifest provides
    /// Capabilities for resolution, so a Capability ID the update drops stops
    /// resolving (`docs/04-capability-model.md`).
    pub fn register(&mut self, manifest: Manifest) {
        for provided in &manifest.capabilities {
            let key = provided.id.to_string();
            if !self.handles.contains_key(&key) {
                self.next_handle += 1;
                self.handles
                    .insert(key, CapabilityId::new(self.next_handle));
            }
        }
        self.manifests.push(manifest);
        self.refresh_provided();
    }

    /// Recomputes the Capability IDs the current Manifests provide.
    ///
    /// A software ID's current Manifest is the most recently registered one; an
    /// update supersedes the previous Manifest. A Capability ID provided by more
    /// than one current Manifest is indexed once.
    fn refresh_provided(&mut self) {
        let mut current: HashMap<&str, &Manifest> = HashMap::new();
        for manifest in &self.manifests {
            current.insert(manifest.identity.id.as_str(), manifest);
        }
        self.provided.clear();
        for manifest in current.values() {
            for provided in &manifest.capabilities {
                self.provided.insert(provided.id.to_string());
            }
        }
    }

    /// Resolves a Capability ID to its handle, or `None` if no current Manifest
    /// provides it.
    #[must_use]
    pub fn resolve_capability(&self, capability: &AirCapabilityId) -> Option<CapabilityId> {
        let key = capability.to_string();
        if self.provided.contains(&key) {
            self.handles.get(&key).copied()
        } else {
            None
        }
    }

    /// The registered Manifests, in registration order.
    ///
    /// A Manifest update appends the superseding Manifest; a software ID's current
    /// Manifest is the last one registered for it.
    #[must_use]
    pub fn manifests(&self) -> &[Manifest] {
        &self.manifests
    }

    /// The number of distinct Capability IDs the current Manifests provide.
    #[must_use]
    pub fn len(&self) -> usize {
        self.provided.len()
    }

    /// Whether no current Manifest provides a Capability ID.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.provided.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use adaptive_core::CapabilityId;
    use adaptive_ir::CapabilityId as AirCapabilityId;

    use super::Registry;
    use crate::manifest::{Manifest, ProvidedCapability, SoftwareIdentity};

    fn capability(id: &str) -> AirCapabilityId {
        AirCapabilityId::new(id.split('.').map(str::to_string).collect())
    }

    fn manifest(software: &str, capabilities: &[&str]) -> Manifest {
        Manifest::new(
            SoftwareIdentity::new(software, software, "1.0.0"),
            capabilities
                .iter()
                .map(|id| ProvidedCapability::new(capability(id), format!("provides {id}")))
                .collect(),
        )
    }

    #[test]
    fn handles_are_assigned_sequentially_in_registration_order() {
        let mut registry = Registry::new();
        registry.register(manifest("csv", &["csv.reader"]));
        registry.register(manifest("stats", &["stats.correlation", "stats.mean"]));

        assert_eq!(
            registry.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(
            registry.resolve_capability(&capability("stats.correlation")),
            Some(CapabilityId::new(2))
        );
        assert_eq!(
            registry.resolve_capability(&capability("stats.mean")),
            Some(CapabilityId::new(3))
        );
        assert_eq!(registry.len(), 3);
    }

    #[test]
    fn a_duplicate_capability_id_keeps_its_handle() {
        let mut registry = Registry::new();
        registry.register(manifest("csv-a", &["csv.reader"]));
        registry.register(manifest("csv-b", &["csv.reader", "csv.writer"]));

        assert_eq!(
            registry.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(
            registry.resolve_capability(&capability("csv.writer")),
            Some(CapabilityId::new(2))
        );
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.manifests().len(), 2);
    }

    #[test]
    fn an_unregistered_capability_is_unresolved() {
        let registry = Registry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.resolve_capability(&capability("csv.reader")), None);
    }

    #[test]
    fn the_same_registration_order_rederives_the_same_handles() {
        // The handle map is not persisted: a registry rebuilt from the same
        // Manifests in the same registration order re-derives identical handles
        // (docs/04-capability-model.md, Stage 0 handle reload and persistence).
        let build = || {
            let mut registry = Registry::new();
            registry.register(manifest("csv", &["csv.reader"]));
            registry.register(manifest("stats", &["stats.mean"]));
            registry
        };
        let first = build();
        let second = build();

        assert_eq!(
            first.resolve_capability(&capability("csv.reader")),
            second.resolve_capability(&capability("csv.reader"))
        );
        assert_eq!(
            first.resolve_capability(&capability("stats.mean")),
            second.resolve_capability(&capability("stats.mean"))
        );
    }

    #[test]
    fn a_different_registration_order_rederives_different_handles() {
        // Cross-order stability is not promised: the same Capability IDs
        // registered in a different order receive different handles.
        let mut forward = Registry::new();
        forward.register(manifest("csv", &["csv.reader"]));
        forward.register(manifest("stats", &["stats.mean"]));

        let mut reversed = Registry::new();
        reversed.register(manifest("stats", &["stats.mean"]));
        reversed.register(manifest("csv", &["csv.reader"]));

        assert_eq!(
            forward.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(
            reversed.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(2))
        );
    }

    #[test]
    fn a_manifest_update_supersedes_the_current_manifest() {
        // Registering a Manifest for an already-registered software ID is an
        // update: the superseding Manifest is the current one (docs/04).
        let mut registry = Registry::new();
        registry.register(manifest("csv", &["csv.reader"]));
        registry.register(manifest("csv", &["csv.reader", "csv.fast_reader"]));

        assert_eq!(
            registry.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(
            registry.resolve_capability(&capability("csv.fast_reader")),
            Some(CapabilityId::new(2))
        );
        // The superseded Manifest stays in the registration sequence.
        assert_eq!(registry.manifests().len(), 2);
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn an_update_dropping_a_capability_removes_it_from_resolution() {
        let mut registry = Registry::new();
        registry.register(manifest("csv", &["csv.reader", "csv.writer"]));
        registry.register(manifest("csv", &["csv.reader"]));

        assert_eq!(
            registry.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(registry.resolve_capability(&capability("csv.writer")), None);
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn a_retained_capability_keeps_its_handle_across_an_update() {
        let mut registry = Registry::new();
        registry.register(manifest("csv", &["csv.reader"]));
        registry.register(manifest("stats", &["stats.mean"]));
        registry.register(manifest("csv", &["csv.reader", "csv.fast_reader"]));

        assert_eq!(
            registry.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(
            registry.resolve_capability(&capability("stats.mean")),
            Some(CapabilityId::new(2))
        );
        assert_eq!(
            registry.resolve_capability(&capability("csv.fast_reader")),
            Some(CapabilityId::new(3))
        );
    }

    #[test]
    fn a_dropped_handle_is_retired_and_never_reused() {
        let mut registry = Registry::new();
        registry.register(manifest("csv", &["csv.reader"]));
        registry.register(manifest("stats", &["stats.mean"]));
        // The update drops csv.reader (handle 1) and introduces csv.fast_reader.
        registry.register(manifest("csv", &["csv.fast_reader"]));

        assert_eq!(registry.resolve_capability(&capability("csv.reader")), None);
        // The introduced Capability takes the next handle, not the retired 1.
        assert_eq!(
            registry.resolve_capability(&capability("csv.fast_reader")),
            Some(CapabilityId::new(3))
        );
    }

    #[test]
    fn a_capability_provided_by_two_manifests_is_indexed_once() {
        // The registry does not judge compatibility: two software IDs may provide
        // the same Capability ID, indexed once at its first appearance.
        let mut registry = Registry::new();
        registry.register(manifest("csv-a", &["csv.reader"]));
        registry.register(manifest("csv-b", &["csv.reader"]));

        assert_eq!(
            registry.resolve_capability(&capability("csv.reader")),
            Some(CapabilityId::new(1))
        );
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn a_reload_replays_the_registration_sequence() {
        // The registration sequence (including an update) is the state a reload
        // replays, so the re-derived handles are identical (docs/04).
        let build = || {
            let mut registry = Registry::new();
            registry.register(manifest("csv", &["csv.reader"]));
            registry.register(manifest("stats", &["stats.mean"]));
            registry.register(manifest("csv", &["csv.reader", "csv.fast_reader"]));
            registry
        };
        let first = build();
        let second = build();

        for id in ["csv.reader", "stats.mean", "csv.fast_reader"] {
            assert_eq!(
                first.resolve_capability(&capability(id)),
                second.resolve_capability(&capability(id))
            );
        }
    }
}

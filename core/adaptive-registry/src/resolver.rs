//! The [`PlanResolver`] the compiler's plan lowering runs against.
//!
//! Resolution has two inputs (`docs/04-capability-model.md`, RFC 0006): the
//! [`Registry`], which resolves a Capability ID to a handle, and the base
//! Workspace's AIR source, which resolves an alias to the Capability ID it binds.
//! The Registry never resolves an alias and the base Workspace never resolves a
//! Capability ID; this type composes the two and implements the compiler's
//! [`PlanResolver`] seam.

use adaptive_compiler::PlanResolver;
use adaptive_core::CapabilityId;
use adaptive_ir::{CapabilityId as AirCapabilityId, WorkspaceDecl};

use crate::registry::Registry;

/// A [`PlanResolver`] over a [`Registry`] and a base Workspace's AIR source.
///
/// A `replace <alias> with <capability-id>` resolves the alias against `base` —
/// the Workspace the plan extends — and the Capability ID against `registry`,
/// exactly as RFC 0006 fixes.
#[derive(Debug)]
pub struct RegistryResolver<'a> {
    registry: &'a Registry,
    base: &'a WorkspaceDecl,
}

impl<'a> RegistryResolver<'a> {
    /// Creates a resolver over `registry` and the base Workspace `base`.
    #[must_use]
    pub fn new(registry: &'a Registry, base: &'a WorkspaceDecl) -> Self {
        Self { registry, base }
    }
}

impl PlanResolver for RegistryResolver<'_> {
    fn resolve_capability(&self, capability: &AirCapabilityId) -> Option<CapabilityId> {
        self.registry.resolve_capability(capability)
    }

    fn resolve_alias(&self, alias: &str) -> Option<CapabilityId> {
        self.base
            .capabilities()
            .find(|declaration| declaration.alias == alias)
            .and_then(|declaration| self.registry.resolve_capability(&declaration.capability))
    }
}

#[cfg(test)]
mod tests {
    use adaptive_compiler::PlanResolver;
    use adaptive_core::CapabilityId;
    use adaptive_ir::{CapabilityId as AirCapabilityId, Declaration, parse};

    use super::RegistryResolver;
    use crate::manifest::{Manifest, ProvidedCapability, SoftwareIdentity};
    use crate::registry::Registry;

    fn capability(id: &str) -> AirCapabilityId {
        AirCapabilityId::new(id.split('.').map(str::to_string).collect())
    }

    fn registry() -> Registry {
        let mut registry = Registry::new();
        registry.register(Manifest::new(
            SoftwareIdentity::new("csv", "csv", "1.0.0"),
            vec![
                ProvidedCapability::new(capability("csv.reader"), "reads CSV"),
                ProvidedCapability::new(capability("csv.fast_reader"), "reads CSV fast"),
            ],
        ));
        registry
    }

    fn base(source: &str) -> adaptive_ir::WorkspaceDecl {
        let document = parse(source).expect("AIR parses");
        let Declaration::Workspace(workspace) = document.declaration else {
            panic!("expected a workspace");
        };
        workspace
    }

    #[test]
    fn a_capability_id_resolves_through_the_registry() {
        let registry = registry();
        let base = base(
            r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
}
"#,
        );
        let resolver = RegistryResolver::new(&registry, &base);

        assert_eq!(
            resolver.resolve_capability(&capability("csv.fast_reader")),
            Some(CapabilityId::new(2))
        );
        assert_eq!(
            resolver.resolve_capability(&capability("csv.missing")),
            None
        );
    }

    #[test]
    fn an_alias_resolves_against_the_base_workspace() {
        let registry = registry();
        let base = base(
            r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
}
"#,
        );
        let resolver = RegistryResolver::new(&registry, &base);

        assert_eq!(resolver.resolve_alias("reader"), Some(CapabilityId::new(1)));
        assert_eq!(resolver.resolve_alias("writer"), None);
    }
}

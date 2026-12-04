//! The combined plan-compilation entry point over a [`Registry`].
//!
//! Compiling an AIR `plan` needs two things the Registry already holds: the
//! [`CapabilityFacts`] the plan's interface composition is checked against, and
//! the [`RegistryResolver`] that resolves the plan's Capability IDs and the base
//! Workspace's aliases ([`docs/04-capability-model.md`], RFC 0006). A caller
//! holding a [`Registry`] and the base Workspace would otherwise build the
//! resolver and pass both to [`adaptive_compiler::compile_plan`] by hand;
//! [`compile_plan`] composes them, so the validate-then-lower pipeline is one
//! call.
//!
//! [`CapabilityFacts`]: adaptive_ir::CapabilityFacts
//! [`docs/04-capability-model.md`]: ../../../docs/04-capability-model.md

pub use adaptive_compiler::{PlanCompileError, PlanLowerError};
use adaptive_core::AdaptationPlan;
use adaptive_ir::{Document, WorkspaceDecl};

use crate::registry::Registry;
use crate::resolver::RegistryResolver;

/// Compiles an AIR plan document against the base Workspace it extends through
/// `registry`.
///
/// This is the Registry-side convenience over
/// [`adaptive_compiler::compile_plan`]: the [`Registry`] supplies the
/// [`CapabilityFacts`] and, composed with `base`, the [`RegistryResolver`], so a
/// caller does not assemble the two inputs by hand. Validation still comes before
/// lowering — a plan the validator rejects is never lowered
/// ([`docs/06-adaptive-compiler.md`]).
///
/// [`CapabilityFacts`]: adaptive_ir::CapabilityFacts
/// [`docs/06-adaptive-compiler.md`]: ../../../docs/06-adaptive-compiler.md
///
/// # Errors
///
/// Returns a [`PlanCompileError`] when `document` is not a plan, when the plan
/// fails validation against `base`, or when a Capability identity or an alias the
/// plan names does not resolve. The error types are re-exported here, so a caller
/// that holds a [`Registry`] can match the failure without naming
/// `adaptive-compiler` directly.
pub fn compile_plan(
    registry: &Registry,
    document: &Document,
    base: &WorkspaceDecl,
) -> Result<AdaptationPlan, PlanCompileError> {
    let resolver = RegistryResolver::new(registry, base);
    adaptive_compiler::compile_plan(document, base, registry, &resolver)
}

#[cfg(test)]
mod tests {
    use adaptive_core::{AdaptationPlan, CapabilityId, PlanOp};
    use adaptive_ir::{CapabilityId as AirCapabilityId, Declaration, ValidationError, parse};

    use super::compile_plan;
    use crate::manifest::{Manifest, ProvidedCapability, SoftwareIdentity};
    use crate::registry::Registry;
    use crate::{PlanCompileError, PlanLowerError};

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

    const BASE: &str = r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
}
"#;

    #[test]
    fn a_registry_compiles_a_plan_against_the_base_in_one_call() {
        // The Registry supplies both the facts and the resolver; the caller only
        // hands over the document and the base.
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader
}
"#,
        )
        .expect("AIR parses");

        let plan = compile_plan(&registry(), &document, &base(BASE)).expect("the plan compiles");

        assert_eq!(
            plan,
            AdaptationPlan::new(vec![PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(2),
            }])
        );
    }

    #[test]
    fn an_unregistered_capability_is_rejected_before_lowering() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr
}
"#,
        )
        .expect("AIR parses");

        let error = compile_plan(&registry(), &document, &base(BASE))
            .expect_err("the capability is not registered");

        assert_eq!(
            error,
            PlanCompileError::Lower(PlanLowerError::UnknownCapability {
                capability: capability("stats.correlation"),
            })
        );
    }

    #[test]
    fn a_plan_against_a_base_that_binds_no_alias_is_rejected() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    replace writer with csv.fast_reader
}
"#,
        )
        .expect("AIR parses");

        let error = compile_plan(&registry(), &document, &base(BASE))
            .expect_err("the base does not bind the alias");

        assert_eq!(
            error,
            PlanCompileError::Validation(vec![ValidationError::UnknownAlias {
                alias: "writer".to_string(),
            }])
        );
    }
}

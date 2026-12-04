//! Lowering an AIR `plan` to the runtime's resolved composition-change plan.
//!
//! A `plan extend` declares a change to an existing workspace
//! ([`docs/05-adaptive-ir.md`]). The compiler lowers it to an
//! [`AdaptationPlan`] — the composition changes the runtime applies — because
//! lowering is a semantic step and belongs to the compiler, not the runtime
//! ([`docs/06-adaptive-compiler.md`]).
//!
//! A plan names Capabilities by their dotted identity and by alias. Resolving
//! those names to registered [`CapabilityId`]s is the Registry's job
//! ([`docs/04-capability-model.md`], #75), so the lowering depends only on the
//! [`PlanResolver`] **seam**: it never depends on a Registry implementation, and
//! an unresolved identity is a [`PlanLowerError`], never a guess.
//!
//! [`docs/04-capability-model.md`]: ../../../docs/04-capability-model.md
//! [`docs/05-adaptive-ir.md`]: ../../../docs/05-adaptive-ir.md
//! [`docs/06-adaptive-compiler.md`]: ../../../docs/06-adaptive-compiler.md

use core::fmt;

use adaptive_core::{AdaptationPlan, CapabilityId, PlanOp};
use adaptive_ir::{
    CapabilityFacts, CapabilityId as AirCapabilityId, Declaration, Document, PlanDecl, PlanItem,
    ValidationError, WorkspaceDecl, validate_plan_with_base,
};

/// The seam a Registry fills for plan lowering.
///
/// The compiler resolves every Capability identity and alias in a plan through
/// this trait and never depends on a Registry implementation. A resolver returns
/// `None` for an identity it cannot resolve; the lowering turns that into a
/// [`PlanLowerError`].
pub trait PlanResolver {
    /// Resolves a dotted AIR Capability ID to the registered Capability.
    fn resolve_capability(&self, capability: &AirCapabilityId) -> Option<CapabilityId>;

    /// Resolves an alias in the base workspace to the Capability bound to it.
    fn resolve_alias(&self, alias: &str) -> Option<CapabilityId>;
}

/// A reason an AIR plan could not be lowered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanLowerError {
    /// A dotted Capability ID in the plan is not registered.
    UnknownCapability {
        /// The Capability ID that did not resolve.
        capability: AirCapabilityId,
    },
    /// A `replace` names an alias the base workspace does not bind.
    UnknownAlias {
        /// The alias that did not resolve.
        alias: String,
    },
    /// A `migrate` declaration is not lowered at Stage 0.
    ///
    /// The state-migration protocol is not implemented yet, so a plan that
    /// declares a migration is rejected rather than lowered without it.
    UnsupportedMigration {
        /// The alias the migration moves state from.
        from: String,
        /// The alias the migration moves state to.
        to: String,
    },
}

impl fmt::Display for PlanLowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCapability { capability } => {
                write!(f, "Capability `{capability}` is not registered")
            }
            Self::UnknownAlias { alias } => {
                write!(f, "alias `{alias}` is not bound in the base workspace")
            }
            Self::UnsupportedMigration { from, to } => {
                write!(
                    f,
                    "a `migrate {from} -> {to}` declaration is not supported at Stage 0"
                )
            }
        }
    }
}

impl std::error::Error for PlanLowerError {}

/// Lowers an AIR `plan` to the runtime's resolved composition-change plan.
///
/// Only the items that change composition are lowered: `add` becomes a
/// [`PlanOp::Bind`] and `replace` becomes a [`PlanOp::Replace`]. The remaining
/// items (`goal`, `type`, `connect`, `interface`, `permission`, `resource`) do
/// not change composition and are not part of the plan. A `migrate` declaration
/// carries state-migration intent the runtime cannot yet apply, so it is
/// **rejected** rather than silently dropped. The version increment is not
/// produced here; the runtime applies it at commit.
///
/// # Errors
///
/// Returns a [`PlanLowerError`] when the resolver cannot resolve a Capability
/// identity or an alias the plan names, or when the plan declares a `migrate`
/// the compiler cannot yet lower.
pub fn lower_plan(
    plan: &PlanDecl,
    resolver: &impl PlanResolver,
) -> Result<AdaptationPlan, PlanLowerError> {
    let mut ops = Vec::new();
    for item in &plan.items {
        match item {
            PlanItem::Add(capability) => {
                let id = resolver
                    .resolve_capability(&capability.capability)
                    .ok_or_else(|| PlanLowerError::UnknownCapability {
                        capability: capability.capability.clone(),
                    })?;
                ops.push(PlanOp::Bind(id));
            }
            PlanItem::Replace(replace) => {
                let from = resolver.resolve_alias(&replace.alias).ok_or_else(|| {
                    PlanLowerError::UnknownAlias {
                        alias: replace.alias.clone(),
                    }
                })?;
                let to = resolver
                    .resolve_capability(&replace.capability)
                    .ok_or_else(|| PlanLowerError::UnknownCapability {
                        capability: replace.capability.clone(),
                    })?;
                ops.push(PlanOp::Replace { from, to });
            }
            PlanItem::Migrate(migration) => {
                return Err(PlanLowerError::UnsupportedMigration {
                    from: migration.from.clone(),
                    to: migration.to.clone(),
                });
            }
            PlanItem::Goal(_)
            | PlanItem::Type(_)
            | PlanItem::Connect(_)
            | PlanItem::Interface(_)
            | PlanItem::Permission(_)
            | PlanItem::Resource(_) => {}
        }
    }
    Ok(AdaptationPlan::new(ops))
}

/// A reason an AIR plan document could not be compiled to an
/// [`AdaptationPlan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanCompileError {
    /// The document is not a plan, so there is no composition change to lower.
    NotAPlan,
    /// The plan document failed validation against the base it extends; nothing
    /// was lowered.
    Validation(Vec<ValidationError>),
    /// The plan passed validation but a name could not be resolved.
    Lower(PlanLowerError),
}

impl fmt::Display for PlanCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAPlan => f.write_str("the document is not a plan"),
            Self::Validation(errors) => {
                write!(f, "the plan failed validation: {errors:?}")
            }
            Self::Lower(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PlanCompileError {}

/// Compiles an AIR plan document against the base Workspace it extends.
///
/// This is the pipeline entry point a caller uses to turn an AIR `plan` into the
/// runtime's composition-change plan. It runs the whole-plan validation of
/// [`validate_plan_with_base`] — the document's schema, aliases and interface
/// composition together with the base-workspace alias resolution of
/// [`validate_plan_against_base`](adaptive_ir::validate_plan_against_base) — and
/// lowers the plan only when it passes, as `docs/05-adaptive-ir.md` fixes ("Only
/// after all five does the compiler lower AIR"). A validation failure is returned
/// as [`PlanCompileError::Validation`] without lowering, so a caller never gets a
/// plan lowered from a document the validator rejected.
///
/// # Errors
///
/// Returns [`PlanCompileError::NotAPlan`] when `document` is not a plan, when the
/// plan fails validation, when the resolver cannot resolve a Capability identity
/// or an alias the plan names, or when the plan declares a `migrate` the compiler
/// cannot yet lower.
pub fn compile_plan(
    document: &Document,
    base: &WorkspaceDecl,
    facts: &impl CapabilityFacts,
    resolver: &impl PlanResolver,
) -> Result<AdaptationPlan, PlanCompileError> {
    let Declaration::Plan(plan) = &document.declaration else {
        return Err(PlanCompileError::NotAPlan);
    };
    let errors = validate_plan_with_base(document, base, facts);
    if !errors.is_empty() {
        return Err(PlanCompileError::Validation(errors));
    }
    lower_plan(plan, resolver).map_err(PlanCompileError::Lower)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use adaptive_core::{AdaptationPlan, CapabilityId, PlanOp};
    use adaptive_ir::{
        CapabilityFacts, CapabilityId as AirCapabilityId, Declaration, Document, PlanDecl,
        ValidationError, WorkspaceDecl, parse,
    };

    use super::{PlanCompileError, PlanLowerError, PlanResolver, compile_plan, lower_plan};

    /// A `CapabilityFacts` stub that declares no UI extension points.
    #[derive(Default)]
    struct NoFacts;

    impl CapabilityFacts for NoFacts {
        fn declares_panel(&self, _capability: &AirCapabilityId, _panel: &str) -> Option<bool> {
            None
        }
    }

    /// Parses an AIR document.
    fn document(source: &str) -> Document {
        parse(source).expect("AIR parses")
    }

    /// Parses the base Workspace a plan extends.
    fn base(source: &str) -> WorkspaceDecl {
        let Declaration::Workspace(workspace) = document(source).declaration else {
            panic!("expected a workspace");
        };
        workspace
    }

    /// A resolver backed by two fixed maps, standing in for the Registry (#75).
    #[derive(Default)]
    struct Registry {
        capabilities: HashMap<String, CapabilityId>,
        aliases: HashMap<String, CapabilityId>,
    }

    impl Registry {
        fn with_capabilities(entries: &[(&str, u64)]) -> Self {
            let mut registry = Self::default();
            for (id, raw) in entries {
                registry
                    .capabilities
                    .insert((*id).to_string(), CapabilityId::new(*raw));
            }
            registry
        }

        fn with_alias(mut self, alias: &str, raw: u64) -> Self {
            self.aliases
                .insert(alias.to_string(), CapabilityId::new(raw));
            self
        }
    }

    impl PlanResolver for Registry {
        fn resolve_capability(&self, capability: &AirCapabilityId) -> Option<CapabilityId> {
            self.capabilities.get(&capability.to_string()).copied()
        }

        fn resolve_alias(&self, alias: &str) -> Option<CapabilityId> {
            self.aliases.get(alias).copied()
        }
    }

    fn plan(source: &str) -> PlanDecl {
        let document = parse(source).expect("AIR parses");
        let Declaration::Plan(plan) = document.declaration else {
            panic!("expected a plan");
        };
        plan
    }

    #[test]
    fn an_add_becomes_a_bind() {
        let registry = Registry::with_capabilities(&[("stats.correlation", 2)]);
        let plan = plan(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr
}
"#,
        );

        let lowered = lower_plan(&plan, &registry).expect("the plan lowers");

        assert_eq!(
            lowered,
            AdaptationPlan::new(vec![PlanOp::Bind(CapabilityId::new(2))])
        );
    }

    #[test]
    fn a_replace_resolves_both_sides() {
        let registry =
            Registry::with_capabilities(&[("csv.fast_reader", 4)]).with_alias("reader", 1);
        let plan = plan(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader
}
"#,
        );

        let lowered = lower_plan(&plan, &registry).expect("the plan lowers");

        assert_eq!(
            lowered,
            AdaptationPlan::new(vec![PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(4),
            }])
        );
    }

    #[test]
    fn items_that_do_not_change_composition_are_ignored() {
        let registry = Registry::with_capabilities(&[("stats.correlation", 2)]);
        let plan = plan(
            r#"
air 0.1;
plan extend "w" {
    goal "add correlation"
    add capability stats.correlation as corr
    connect reader.rows -> corr.input
    interface { panel "p" { corr } }
}
"#,
        );

        let lowered = lower_plan(&plan, &registry).expect("the plan lowers");

        assert_eq!(lowered.ops(), &[PlanOp::Bind(CapabilityId::new(2))]);
    }

    #[test]
    fn a_migrate_is_rejected_instead_of_silently_dropped() {
        let registry = Registry::with_capabilities(&[]);
        let plan = plan(
            r#"
air 0.1;
plan extend "w" {
    migrate reader -> reader by re-derive
}
"#,
        );

        let error = lower_plan(&plan, &registry).expect_err("a migrate is not lowered");

        assert_eq!(
            error,
            PlanLowerError::UnsupportedMigration {
                from: "reader".to_string(),
                to: "reader".to_string(),
            }
        );
    }

    #[test]
    fn an_unregistered_capability_is_rejected() {
        let registry = Registry::default();
        let plan = plan(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr
}
"#,
        );

        let error = lower_plan(&plan, &registry).expect_err("the identity is unresolved");

        assert_eq!(
            error,
            PlanLowerError::UnknownCapability {
                capability: AirCapabilityId::new(vec![
                    "stats".to_string(),
                    "correlation".to_string()
                ]),
            }
        );
    }

    #[test]
    fn an_unbound_alias_is_rejected() {
        let registry = Registry::with_capabilities(&[("csv.fast_reader", 4)]);
        let plan = plan(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader
}
"#,
        );

        let error = lower_plan(&plan, &registry).expect_err("the alias is unresolved");

        assert_eq!(
            error,
            PlanLowerError::UnknownAlias {
                alias: "reader".to_string(),
            }
        );
    }

    #[test]
    fn compile_plan_validates_against_the_base_and_lowers() {
        let registry =
            Registry::with_capabilities(&[("csv.fast_reader", 4)]).with_alias("reader", 1);
        let base = base(
            r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
}
"#,
        );
        let document = document(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader
}
"#,
        );

        let lowered =
            compile_plan(&document, &base, &NoFacts, &registry).expect("the plan compiles");

        assert_eq!(
            lowered,
            AdaptationPlan::new(vec![PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(4),
            }])
        );
    }

    #[test]
    fn compile_plan_rejects_an_alias_the_base_does_not_bind() {
        // The base does not bind `reader`, so validation fails before lowering;
        // the resolver would also reject it, but the validation error wins.
        let registry =
            Registry::with_capabilities(&[("csv.fast_reader", 4)]).with_alias("reader", 1);
        let base = base(
            r#"
air 0.1;
workspace "w" {
    capability csv.reader as other
}
"#,
        );
        let document = document(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader
}
"#,
        );

        let error = compile_plan(&document, &base, &NoFacts, &registry)
            .expect_err("the base does not bind the alias");

        assert_eq!(
            error,
            PlanCompileError::Validation(vec![ValidationError::UnknownAlias {
                alias: "reader".to_string(),
            }])
        );
    }

    #[test]
    fn compile_plan_rejects_a_document_that_is_not_a_plan() {
        let registry = Registry::default();
        let base = base(
            r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
}
"#,
        );

        let error = compile_plan(&base_document(), &base, &NoFacts, &registry)
            .expect_err("a workspace is not a plan");

        assert_eq!(error, PlanCompileError::NotAPlan);
    }

    fn base_document() -> Document {
        document(
            r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
}
"#,
        )
    }
}

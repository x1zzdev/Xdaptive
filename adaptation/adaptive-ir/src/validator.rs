//! The Stage 0 AIR validator skeleton.
//!
//! `docs/05-adaptive-ir.md` requires five validation steps before execution:
//! parse, type check, dependency check, permission check and resource check.
//! The parser covers the parse step. This module implements the checks that need
//! no registry or manifest — the schema-version rule and the internal
//! consistency of aliases — and is the seam where the registry-backed steps
//! attach. A plan is checked for duplicate bindings and for the interface
//! composition its own `add`/`replace` aliases resolve; a panel placing a
//! base-workspace alias is left to the base, which the validator does not hold.
//!
//! [`validate_plan_against_base`] supplies that base: given the Workspace a plan
//! extends, it resolves every alias the plan references against the aliases the
//! plan `add`s plus the base's, as RFC 0006 §3 requires of the dependency check.
//! [`validate_plan_with_base`] runs that base half together with the document half
//! in one call, so a caller holding a plan document and its base does not combine
//! the two results by hand.

use core::fmt;
use std::collections::HashSet;

use crate::ast::{
    Assertion, BodyItem, CapabilityDecl, CapabilityId, Declaration, Document, InterfaceDecl,
    PlanDecl, PlanItem, SchemaVersion, WorkspaceDecl, WorkspaceItem,
};

/// The major schema version the Stage 0 compiler accepts.
const SUPPORTED_MAJOR: u32 = 0;
/// The newest minor schema version the Stage 0 compiler accepts.
const SUPPORTED_MINOR: u32 = 1;

/// The registry-backed Capability facts the interface-composition check reads.
///
/// AIR's interface composition names the panels and binds Capabilities to them
/// ([`docs/05-adaptive-ir.md`]); a Capability declares the UI surfaces it can fill
/// as extension points in its Manifest ([`docs/04-capability-model.md`], #99). The
/// validator matches the two through this seam, so it never depends on a Registry
/// implementation — the same shape as the compiler's `PlanResolver` seam.
///
/// [`docs/04-capability-model.md`]: ../../../docs/04-capability-model.md
/// [`docs/05-adaptive-ir.md`]: ../../../docs/05-adaptive-ir.md
pub trait CapabilityFacts {
    /// Whether `capability` declares a **panel** UI extension point named
    /// `panel`, or `None` when no current Manifest provides `capability`.
    ///
    /// AIR's Stage 0 interface composition places panels only (RFC 0003 §3), so
    /// the match requires a `panel`-kind extension point, never a `control`.
    fn declares_panel(&self, capability: &CapabilityId, panel: &str) -> Option<bool>;
}

/// A problem found while validating an AIR document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationError {
    /// The document's major schema version is not supported.
    UnsupportedSchemaMajor {
        /// The major version the document declares.
        found: u32,
    },
    /// The document's minor schema version is newer than supported.
    UnsupportedSchemaMinor {
        /// The minor version the document declares.
        found: u32,
    },
    /// Two Capabilities are bound to the same alias.
    DuplicateAlias {
        /// The alias that is declared more than once.
        alias: String,
    },
    /// A port or panel reference names an alias the workspace does not declare.
    UnknownAlias {
        /// The alias that is not declared.
        alias: String,
    },
    /// A panel places a Capability that does not declare a matching UI extension
    /// point (RFC 0004 §2, #99).
    MissingUiExtensionPoint {
        /// The alias the panel places.
        alias: String,
        /// The panel name the Capability does not declare.
        panel: String,
    },
    /// Two panels in one interface composition share a name (RFC 0007 §2).
    DuplicatePanelName {
        /// The panel name that is declared more than once.
        panel: String,
    },
    /// One alias appears more than once in the same panel (RFC 0007 §2).
    DuplicatePlacement {
        /// The panel the alias is placed in more than once.
        panel: String,
        /// The alias that is placed more than once.
        alias: String,
    },
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaMajor { found } => {
                write!(f, "unsupported AIR schema major version {found}")
            }
            Self::UnsupportedSchemaMinor { found } => {
                write!(f, "unsupported AIR schema minor version {found}")
            }
            Self::DuplicateAlias { alias } => {
                write!(f, "alias `{alias}` is declared more than once")
            }
            Self::UnknownAlias { alias } => {
                write!(f, "alias `{alias}` is not declared")
            }
            Self::MissingUiExtensionPoint { alias, panel } => {
                write!(
                    f,
                    "Capability `{alias}` does not declare a `panel` UI extension point named `{panel}`"
                )
            }
            Self::DuplicatePanelName { panel } => {
                write!(f, "panel `{panel}` is declared more than once")
            }
            Self::DuplicatePlacement { panel, alias } => {
                write!(
                    f,
                    "alias `{alias}` is placed more than once in panel `{panel}`"
                )
            }
        }
    }
}

impl std::error::Error for ValidationError {}

/// Validates a parsed AIR document, returning every problem found.
///
/// An empty result means the document passed the checks implemented at Stage 0.
#[must_use]
pub fn validate(document: &Document) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    check_schema(document.schema, &mut errors);
    match &document.declaration {
        Declaration::Workspace(workspace) => validate_workspace(workspace, &mut errors),
        Declaration::Plan(plan) => validate_plan(plan, &mut errors),
    }
    errors
}

/// Validates a parsed AIR document against the registry-backed facts, returning
/// every problem found.
///
/// This runs every check [`validate`] runs, then the interface-composition check
/// that needs a Capability's declared UI extension points (#99). An empty result
/// means the document passed every check implemented at Stage 0.
#[must_use]
pub fn validate_with(document: &Document, facts: &impl CapabilityFacts) -> Vec<ValidationError> {
    let mut errors = validate(document);
    match &document.declaration {
        Declaration::Workspace(workspace) => {
            check_interface_composition(workspace, facts, &mut errors);
        }
        Declaration::Plan(plan) => check_plan_interface_composition(plan, facts, &mut errors),
    }
    errors
}

/// Validates a plan's alias references and its base-workspace panel placements
/// against the base Workspace it extends, returning every problem found.
///
/// RFC 0006 §3 makes alias resolution a fail-closed, validation-time step: an
/// alias MUST resolve against the base Workspace's AIR source. A plan resolves a
/// `connect`, a contract assertion, a gate, a `migrate` and a panel placement
/// against the aliases it `add`s plus the base's; a `replace` resolves its own
/// alias against the base, since it swaps the implementation behind an existing
/// binding. This is the plan half of the dependency check
/// ([`docs/05-adaptive-ir.md`] step 3); the document half is [`validate`], so a
/// caller runs both and combines the results.
///
/// It also completes the plan's interface-composition check for a panel placing a
/// base-workspace alias (#99): [`validate_with`] resolves only the plan's own
/// `add`/`replace` aliases, because a plan document does not carry its base, so
/// the base-workspace aliases are matched here against the base's Capability
/// declarations and `facts`.
///
/// This is the base half of the plan's validation; the document half is
/// [`validate_with`]. A caller that holds the whole plan document runs both
/// through [`validate_plan_with_base`] rather than calling each and concatenating.
///
/// [`docs/05-adaptive-ir.md`]: ../../../docs/05-adaptive-ir.md
#[must_use]
pub fn validate_plan_against_base(
    plan: &PlanDecl,
    base: &WorkspaceDecl,
    facts: &impl CapabilityFacts,
) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    check_plan_references(plan, base, &mut errors);
    check_plan_base_interface_composition(plan, base, facts, &mut errors);
    errors
}

/// Validates a plan document against the base Workspace it extends, returning
/// every problem found.
///
/// This is the convenience entry point that runs the two halves of the plan's
/// validation together: [`validate_with`] on the plan document (schema, duplicate
/// aliases and the plan's own `add`/`replace` interface composition) and
/// [`validate_plan_against_base`] against the base (alias resolution and the panel
/// placements that name a base-workspace alias). A caller no longer has to call
/// both and combine the results, and the two halves cover disjoint placements, so
/// no error is reported twice.
///
/// A document that is not a plan has no base to resolve against, so only
/// [`validate_with`] applies.
#[must_use]
pub fn validate_plan_with_base(
    document: &Document,
    base: &WorkspaceDecl,
    facts: &impl CapabilityFacts,
) -> Vec<ValidationError> {
    let mut errors = validate_with(document, facts);
    if let Declaration::Plan(plan) = &document.declaration {
        errors.extend(validate_plan_against_base(plan, base, facts));
    }
    errors
}

/// Enforces the schema-version rule of RFC 0003 §1.
fn check_schema(schema: SchemaVersion, errors: &mut Vec<ValidationError>) {
    if schema.major != SUPPORTED_MAJOR {
        errors.push(ValidationError::UnsupportedSchemaMajor {
            found: schema.major,
        });
    } else if schema.minor > SUPPORTED_MINOR {
        errors.push(ValidationError::UnsupportedSchemaMinor {
            found: schema.minor,
        });
    }
}

/// Checks a workspace's aliases and the references to them.
fn validate_workspace(workspace: &WorkspaceDecl, errors: &mut Vec<ValidationError>) {
    let aliases: Vec<&str> = workspace
        .capabilities()
        .map(|capability| capability.alias.as_str())
        .collect();
    report_duplicates(&aliases, errors);
    for item in &workspace.items {
        match item {
            WorkspaceItem::Capability(capability) => check_capability(capability, &aliases, errors),
            WorkspaceItem::Connect(connection) => {
                check_alias(&connection.from.alias, &aliases, errors);
                check_alias(&connection.to.alias, &aliases, errors);
            }
            WorkspaceItem::Interface(interface) => check_interface(interface, &aliases, errors),
            WorkspaceItem::Goal(_)
            | WorkspaceItem::Type(_)
            | WorkspaceItem::Permission(_)
            | WorkspaceItem::Resource(_) => {}
        }
    }
}

/// Checks a plan's own bindings for duplicates.
fn validate_plan(plan: &PlanDecl, errors: &mut Vec<ValidationError>) {
    let mut aliases = Vec::new();
    for item in &plan.items {
        match item {
            PlanItem::Add(capability) => aliases.push(capability.alias.as_str()),
            PlanItem::Replace(replace) => aliases.push(replace.alias.as_str()),
            _ => {}
        }
    }
    report_duplicates(&aliases, errors);
}

/// Checks the ports a Capability's contracts and gate reference.
fn check_capability(
    capability: &CapabilityDecl,
    aliases: &[&str],
    errors: &mut Vec<ValidationError>,
) {
    check_contracts(&capability.body, capability.gate.as_ref(), aliases, errors);
}

/// Checks the ports a body's contracts and an optional gate reference.
fn check_contracts(
    body: &[BodyItem],
    gate: Option<&Assertion>,
    aliases: &[&str],
    errors: &mut Vec<ValidationError>,
) {
    for item in body {
        match item {
            BodyItem::Requires(assertion) | BodyItem::Ensures(assertion) => {
                check_alias(&assertion.port.alias, aliases, errors);
            }
            BodyItem::Setting(_) => {}
        }
    }
    if let Some(gate) = gate {
        check_alias(&gate.port.alias, aliases, errors);
    }
}

/// Checks every alias a plan references against the aliases it `add`s and the
/// aliases its base Workspace binds (RFC 0006 §3).
///
/// A `replace` is the exception: it swaps the implementation behind an existing
/// binding, so its alias MUST resolve against the base, not against the plan's
/// own `add`s.
fn check_plan_references(plan: &PlanDecl, base: &WorkspaceDecl, errors: &mut Vec<ValidationError>) {
    let base_aliases: Vec<&str> = base
        .capabilities()
        .map(|capability| capability.alias.as_str())
        .collect();
    let mut known: Vec<&str> = base_aliases.clone();
    for item in &plan.items {
        if let PlanItem::Add(capability) = item {
            known.push(capability.alias.as_str());
        }
    }

    for item in &plan.items {
        match item {
            PlanItem::Add(capability) => {
                check_contracts(&capability.body, capability.gate.as_ref(), &known, errors);
            }
            PlanItem::Replace(replace) => {
                check_alias(&replace.alias, &base_aliases, errors);
                check_contracts(&replace.body, replace.gate.as_ref(), &known, errors);
            }
            PlanItem::Connect(connection) => {
                check_alias(&connection.from.alias, &known, errors);
                check_alias(&connection.to.alias, &known, errors);
            }
            PlanItem::Interface(interface) => check_interface(interface, &known, errors),
            PlanItem::Migrate(migration) => {
                check_alias(&migration.from, &known, errors);
                check_alias(&migration.to, &known, errors);
            }
            PlanItem::Goal(_)
            | PlanItem::Type(_)
            | PlanItem::Permission(_)
            | PlanItem::Resource(_) => {}
        }
    }
}

/// Checks the aliases a panel shows and the interface-composition uniqueness
/// rules (RFC 0007 §2).
///
/// Panel names MUST be unique within one interface composition, and one alias
/// MUST NOT appear more than once in the same panel
/// ([`docs/05-adaptive-ir.md`]).
///
/// [`docs/05-adaptive-ir.md`]: ../../../docs/05-adaptive-ir.md
fn check_interface(interface: &InterfaceDecl, aliases: &[&str], errors: &mut Vec<ValidationError>) {
    let mut seen_panels = HashSet::new();
    for panel in &interface.panels {
        if !seen_panels.insert(panel.name.as_str()) {
            errors.push(ValidationError::DuplicatePanelName {
                panel: panel.name.clone(),
            });
        }
        let mut seen_placements = HashSet::new();
        for alias in &panel.capabilities {
            check_alias(alias, aliases, errors);
            if !seen_placements.insert(alias.as_str()) {
                errors.push(ValidationError::DuplicatePlacement {
                    panel: panel.name.clone(),
                    alias: alias.clone(),
                });
            }
        }
    }
}

/// Checks that each panel's Capabilities declare a matching UI extension point
/// (RFC 0004 §2, #99).
///
/// A Capability a panel places MUST declare a `panel`-kind UI extension point
/// with the panel's name. An alias the workspace does not declare is left to
/// [`check_interface`]; a Capability the facts source does not know is left to the
/// registry-backed dependency check.
fn check_interface_composition(
    workspace: &WorkspaceDecl,
    facts: &impl CapabilityFacts,
    errors: &mut Vec<ValidationError>,
) {
    for item in &workspace.items {
        let WorkspaceItem::Interface(interface) = item else {
            continue;
        };
        for panel in &interface.panels {
            for alias in &panel.capabilities {
                let Some(declaration) = workspace
                    .capabilities()
                    .find(|capability| &capability.alias == alias)
                else {
                    continue;
                };
                if facts.declares_panel(&declaration.capability, &panel.name) == Some(false) {
                    errors.push(ValidationError::MissingUiExtensionPoint {
                        alias: alias.clone(),
                        panel: panel.name.clone(),
                    });
                }
            }
        }
    }
}

/// Checks that each panel's plan-local Capabilities declare a matching UI
/// extension point (RFC 0004 §2, #99).
///
/// A plan's interface composition may place a Capability the plan `add`s or
/// `replace`s, or one the base workspace binds. Only the plan-local aliases can be
/// resolved here — a plan document does not carry its base — so a panel placing a
/// base-workspace alias is resolved by [`validate_plan_against_base`] against the
/// base, while a plan-local alias whose Capability does not declare the panel
/// fails closed.
fn check_plan_interface_composition(
    plan: &PlanDecl,
    facts: &impl CapabilityFacts,
    errors: &mut Vec<ValidationError>,
) {
    for item in &plan.items {
        let PlanItem::Interface(interface) = item else {
            continue;
        };
        for panel in &interface.panels {
            for alias in &panel.capabilities {
                let Some(capability) = plan_local_capability(plan, alias) else {
                    continue;
                };
                if facts.declares_panel(capability, &panel.name) == Some(false) {
                    errors.push(ValidationError::MissingUiExtensionPoint {
                        alias: alias.clone(),
                        panel: panel.name.clone(),
                    });
                }
            }
        }
    }
}

/// The Capability ID a plan binds to `alias` through an `add` or `replace`, or
/// `None` when the alias belongs to the base workspace.
fn plan_local_capability<'a>(plan: &'a PlanDecl, alias: &str) -> Option<&'a CapabilityId> {
    plan.items.iter().find_map(|item| match item {
        PlanItem::Add(capability) if capability.alias == alias => Some(&capability.capability),
        PlanItem::Replace(replace) if replace.alias == alias => Some(&replace.capability),
        _ => None,
    })
}

/// Checks that each panel's base-workspace Capabilities declare a matching UI
/// extension point (RFC 0004 §2, #99).
///
/// A plan's interface composition may place a Capability the plan `add`s or
/// `replace`s, or one the base workspace binds. [`check_plan_interface_composition`]
/// resolves the plan-local aliases, which need no base; a panel placing a
/// base-workspace alias is resolved here, against the base the plan extends, so
/// the same extension-point match applies. An alias neither the plan nor the base
/// binds is left to [`check_interface`], and a Capability the facts source does
/// not know is left to the registry-backed dependency check.
fn check_plan_base_interface_composition(
    plan: &PlanDecl,
    base: &WorkspaceDecl,
    facts: &impl CapabilityFacts,
    errors: &mut Vec<ValidationError>,
) {
    for item in &plan.items {
        let PlanItem::Interface(interface) = item else {
            continue;
        };
        for panel in &interface.panels {
            for alias in &panel.capabilities {
                if plan_local_capability(plan, alias).is_some() {
                    continue;
                }
                let Some(declaration) = base
                    .capabilities()
                    .find(|capability| &capability.alias == alias)
                else {
                    continue;
                };
                if facts.declares_panel(&declaration.capability, &panel.name) == Some(false) {
                    errors.push(ValidationError::MissingUiExtensionPoint {
                        alias: alias.clone(),
                        panel: panel.name.clone(),
                    });
                }
            }
        }
    }
}

/// Reports every alias that appears more than once.
fn report_duplicates(aliases: &[&str], errors: &mut Vec<ValidationError>) {
    let mut seen = HashSet::new();
    for alias in aliases {
        if !seen.insert(*alias) {
            errors.push(ValidationError::DuplicateAlias {
                alias: (*alias).to_string(),
            });
        }
    }
}

/// Reports `alias` if the workspace does not declare it.
fn check_alias(alias: &str, aliases: &[&str], errors: &mut Vec<ValidationError>) {
    if !aliases.contains(&alias) {
        errors.push(ValidationError::UnknownAlias {
            alias: alias.to_string(),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        CapabilityFacts, ValidationError, validate, validate_plan_against_base,
        validate_plan_with_base, validate_with,
    };
    use crate::ast::{CapabilityId, Declaration, WorkspaceDecl};
    use crate::parse;

    /// A facts source backed by the `panel` extension points each Capability ID
    /// declares; an absent ID stands for an unregistered Capability.
    #[derive(Default)]
    struct StubFacts {
        panels: HashMap<String, Vec<String>>,
    }

    impl StubFacts {
        fn with_panel(mut self, capability: &str, panel: &str) -> Self {
            self.panels
                .entry(capability.to_string())
                .or_default()
                .push(panel.to_string());
            self
        }
    }

    impl CapabilityFacts for StubFacts {
        fn declares_panel(&self, capability: &CapabilityId, panel: &str) -> Option<bool> {
            let points = self.panels.get(&capability.to_string())?;
            Some(points.iter().any(|point| point == panel))
        }
    }

    #[test]
    fn a_consistent_workspace_has_no_errors() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as first
    capability c.d as second
    connect first.out -> second.in
    interface { panel "p" { first } }
}
"#,
        )
        .unwrap();
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn duplicate_aliases_are_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as dup
    capability c.d as dup
}
"#,
        )
        .unwrap();
        assert_eq!(
            validate(&document),
            vec![ValidationError::DuplicateAlias {
                alias: "dup".to_string(),
            }]
        );
    }

    #[test]
    fn duplicate_panel_names_are_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as first
    interface {
        panel "p" { first }
        panel "p" { first }
    }
}
"#,
        )
        .unwrap();
        assert_eq!(
            validate(&document),
            vec![ValidationError::DuplicatePanelName {
                panel: "p".to_string(),
            }]
        );
    }

    #[test]
    fn a_duplicate_placement_in_a_panel_is_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as first
    interface { panel "p" { first first } }
}
"#,
        )
        .unwrap();
        assert_eq!(
            validate(&document),
            vec![ValidationError::DuplicatePlacement {
                panel: "p".to_string(),
                alias: "first".to_string(),
            }]
        );
    }

    #[test]
    fn unknown_aliases_are_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as first
    connect first.out -> second.in
}
"#,
        )
        .unwrap();
        assert_eq!(
            validate(&document),
            vec![ValidationError::UnknownAlias {
                alias: "second".to_string(),
            }]
        );
    }

    #[test]
    fn an_unsupported_schema_is_reported() {
        let newer_major = parse("air 2.0; workspace \"w\" {}").unwrap();
        assert_eq!(
            validate(&newer_major),
            vec![ValidationError::UnsupportedSchemaMajor { found: 2 }]
        );

        let newer_minor = parse("air 0.2; workspace \"w\" {}").unwrap();
        assert_eq!(
            validate(&newer_minor),
            vec![ValidationError::UnsupportedSchemaMinor { found: 2 }]
        );
    }

    #[test]
    fn a_panel_matching_a_declared_extension_point_has_no_errors() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        let facts = StubFacts::default().with_panel("data.viewer", "data");

        assert!(validate_with(&document, &facts).is_empty());
    }

    #[test]
    fn a_panel_without_a_matching_extension_point_is_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        // The Capability declares a different panel name, so the placement does
        // not match.
        let facts = StubFacts::default().with_panel("data.viewer", "other");

        assert_eq!(
            validate_with(&document, &facts),
            vec![ValidationError::MissingUiExtensionPoint {
                alias: "viewer".to_string(),
                panel: "data".to_string(),
            }]
        );
    }

    #[test]
    fn an_unregistered_capability_is_left_to_the_dependency_check() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        // The facts source knows no Capability, so the composition check stays
        // silent; an unregistered Capability is the dependency check's concern.
        let facts = StubFacts::default();

        assert!(validate_with(&document, &facts).is_empty());
    }

    #[test]
    fn validate_without_facts_ignores_the_composition_match() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();

        assert!(validate(&document).is_empty());
    }

    #[test]
    fn a_plan_panel_placing_an_added_capability_is_checked() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    add capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();

        let matching = StubFacts::default().with_panel("data.viewer", "data");
        assert!(validate_with(&document, &matching).is_empty());

        let mismatched = StubFacts::default().with_panel("data.viewer", "other");
        assert_eq!(
            validate_with(&document, &mismatched),
            vec![ValidationError::MissingUiExtensionPoint {
                alias: "viewer".to_string(),
                panel: "data".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_panel_placing_a_replaced_capability_is_checked() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    replace viewer with data.viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        // The replacement Capability does not declare the placed panel.
        let facts = StubFacts::default().with_panel("data.viewer", "other");

        assert_eq!(
            validate_with(&document, &facts),
            vec![ValidationError::MissingUiExtensionPoint {
                alias: "viewer".to_string(),
                panel: "data".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_panel_placing_a_base_alias_is_left_to_the_base() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        // `viewer` is not plan-local, so `validate_with` does not hold its
        // Capability; `validate_plan_against_base` resolves it against the base.
        let facts = StubFacts::default();

        assert!(validate_with(&document, &facts).is_empty());
    }

    #[test]
    fn a_plan_panel_placing_a_base_alias_matching_its_extension_point_validates() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    interface { panel "data" { viewer } }
}
"#,
        );
        // The base's `viewer` declares the placed panel, so the match holds.
        let facts = StubFacts::default().with_panel("data.viewer", "data");

        assert!(validate_plan_against_base(&plan, &base(BASE), &facts).is_empty());
    }

    #[test]
    fn a_plan_panel_placing_a_base_alias_without_a_matching_extension_point_is_reported() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    interface { panel "data" { viewer } }
}
"#,
        );
        // The base's `viewer` declares a different panel, so the placement fails
        // even though the base's own interface composition never places it.
        let facts = StubFacts::default().with_panel("data.viewer", "other");

        assert_eq!(
            validate_plan_against_base(&plan, &base(BASE), &facts),
            vec![ValidationError::MissingUiExtensionPoint {
                alias: "viewer".to_string(),
                panel: "data".to_string(),
            }]
        );
    }

    /// The base Workspace a plan extends, parsed from AIR.
    fn base(source: &str) -> WorkspaceDecl {
        let document = parse(source).expect("AIR parses");
        let Declaration::Workspace(workspace) = document.declaration else {
            panic!("expected a workspace");
        };
        workspace
    }

    fn plan_decl(source: &str) -> crate::ast::PlanDecl {
        let document = parse(source).expect("AIR parses");
        let Declaration::Plan(plan) = document.declaration else {
            panic!("expected a plan");
        };
        plan
    }

    const BASE: &str = r#"
air 0.1;
workspace "w" {
    capability csv.reader as reader
    capability data.viewer as viewer
}
"#;

    #[test]
    fn a_plan_connect_resolving_against_the_base_and_its_adds_validates() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr
    connect reader.rows -> corr.input
    connect corr.result -> viewer.input
}
"#,
        );

        assert!(validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()).is_empty());
    }

    #[test]
    fn a_plan_connect_to_an_unknown_alias_is_reported() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    connect reader.rows -> writer.input
}
"#,
        );

        assert_eq!(
            validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()),
            vec![ValidationError::UnknownAlias {
                alias: "writer".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_contract_resolving_against_the_base_validates() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader {
        requires reader.value > 0;
        ensures reader.value != 0;
    }
}
"#,
        );

        assert!(validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()).is_empty());
    }

    #[test]
    fn a_plan_contract_to_an_unknown_alias_is_reported() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr {
        requires missing.input > 0;
    }
}
"#,
        );

        assert_eq!(
            validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()),
            vec![ValidationError::UnknownAlias {
                alias: "missing".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_gate_to_an_unknown_alias_is_reported() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr when missing.flag == true
}
"#,
        );

        assert_eq!(
            validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()),
            vec![ValidationError::UnknownAlias {
                alias: "missing".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_migrate_to_an_unknown_alias_is_reported() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    migrate reader -> missing by re-derive
}
"#,
        );

        assert_eq!(
            validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()),
            vec![ValidationError::UnknownAlias {
                alias: "missing".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_panel_placing_an_unknown_alias_is_reported() {
        let plan = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    interface { panel "data" { viewer missing } }
}
"#,
        );

        assert_eq!(
            validate_plan_against_base(&plan, &base(BASE), &StubFacts::default()),
            vec![ValidationError::UnknownAlias {
                alias: "missing".to_string(),
            }]
        );
    }

    #[test]
    fn a_plan_replace_resolves_its_alias_against_the_base() {
        let valid = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    replace reader with csv.fast_reader
}
"#,
        );
        assert!(validate_plan_against_base(&valid, &base(BASE), &StubFacts::default()).is_empty());

        // The alias is not bound in the base, so the swap has nothing to replace.
        let invalid = plan_decl(
            r#"
air 0.1;
plan extend "w" {
    replace missing with csv.fast_reader
}
"#,
        );
        assert_eq!(
            validate_plan_against_base(&invalid, &base(BASE), &StubFacts::default()),
            vec![ValidationError::UnknownAlias {
                alias: "missing".to_string(),
            }]
        );
    }

    #[test]
    fn validate_plan_with_base_combines_the_document_and_base_halves() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    add capability stats.correlation as corr
    add capability stats.other as corr
    connect corr.result -> missing.input
}
"#,
        )
        .unwrap();

        // The document half reports the duplicate alias; the base half reports the
        // unresolved reference. The combined entry point returns both.
        assert_eq!(
            validate_plan_with_base(&document, &base(BASE), &StubFacts::default()),
            vec![
                ValidationError::DuplicateAlias {
                    alias: "corr".to_string(),
                },
                ValidationError::UnknownAlias {
                    alias: "missing".to_string(),
                },
            ]
        );
    }

    #[test]
    fn validate_plan_with_base_reports_a_base_alias_placement_once() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        // `viewer` is not plan-local, so only the base half checks the placement;
        // the two halves cover disjoint placements, so it is not reported twice.
        let facts = StubFacts::default().with_panel("data.viewer", "other");

        assert_eq!(
            validate_plan_with_base(&document, &base(BASE), &facts),
            vec![ValidationError::MissingUiExtensionPoint {
                alias: "viewer".to_string(),
                panel: "data".to_string(),
            }]
        );
    }

    #[test]
    fn validate_plan_with_base_reports_a_plan_local_placement_once() {
        let document = parse(
            r#"
air 0.1;
plan extend "w" {
    add capability data.viewer as local
    interface { panel "data" { local } }
}
"#,
        )
        .unwrap();
        // `local` is plan-local, so only the document half checks it; the base half
        // skips it, so the placement is not reported twice.
        let facts = StubFacts::default().with_panel("data.viewer", "other");

        assert_eq!(
            validate_plan_with_base(&document, &base(BASE), &facts),
            vec![ValidationError::MissingUiExtensionPoint {
                alias: "local".to_string(),
                panel: "data".to_string(),
            }]
        );
    }

    #[test]
    fn validate_plan_with_base_ignores_the_base_for_a_workspace_document() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
        )
        .unwrap();
        // A workspace does not extend a base, so the base argument is unused and
        // the result matches `validate_with`.
        let facts = StubFacts::default().with_panel("data.viewer", "other");

        assert_eq!(
            validate_plan_with_base(&document, &base(BASE), &facts),
            validate_with(&document, &facts)
        );
    }
}

//! The registry-backed interface-composition check: Manifest → Registry → AIR
//! validation.
//!
//! A panel names a UI surface and binds a Capability to it; the Capability
//! declares the surfaces it can fill as UI extension points in its Manifest
//! (`docs/04-capability-model.md`, #99). The validator matches the two through the
//! [`CapabilityFacts`] seam, which the [`Registry`] implements, so an AIR
//! workspace is validated against the registered declarations. A plan is checked
//! the same way: the document half resolves the plan's own `add`/`replace` aliases
//! ([`validate_with`]) and the base half resolves a panel placing a base-workspace
//! alias against the base it extends ([`validate_plan_against_base`], #99).

use adaptive_ir::{
    CapabilityId as AirCapabilityId, Declaration, ValidationError, WorkspaceDecl, parse,
    validate_plan_against_base, validate_plan_with_base, validate_with,
};
use adaptive_registry::{
    Manifest, ProvidedCapability, Registry, SoftwareIdentity, UiExtensionKind, UiExtensionPoint,
};

fn capability(id: &str) -> AirCapabilityId {
    AirCapabilityId::new(id.split('.').map(str::to_string).collect())
}

/// A registry whose viewer declares a `data` panel extension point.
fn registry() -> Registry {
    let mut viewer = ProvidedCapability::new(capability("data.viewer"), "shows data");
    viewer.ui_extension_points = vec![UiExtensionPoint::new("data", UiExtensionKind::Panel)];
    let mut registry = Registry::new();
    registry.register(Manifest::new(
        SoftwareIdentity::new("data", "data", "1.0.0"),
        vec![viewer],
    ));
    registry
}

#[test]
fn a_panel_matching_a_registered_extension_point_validates() {
    let document = parse(
        r#"
air 0.1;
workspace "sales-analysis" {
    capability data.viewer as viewer
    interface { panel "data" { viewer } }
}
"#,
    )
    .expect("AIR parses");

    assert!(validate_with(&document, &registry()).is_empty());
}

#[test]
fn a_panel_without_a_registered_extension_point_is_rejected() {
    let document = parse(
        r#"
air 0.1;
workspace "sales-analysis" {
    capability data.viewer as viewer
    interface { panel "summary" { viewer } }
}
"#,
    )
    .expect("AIR parses");

    assert_eq!(
        validate_with(&document, &registry()),
        vec![ValidationError::MissingUiExtensionPoint {
            alias: "viewer".to_string(),
            panel: "summary".to_string(),
        }]
    );
}

#[test]
fn a_plan_panel_placing_a_registered_capability_is_checked() {
    let document = parse(
        r#"
air 0.1;
plan extend "sales-analysis" {
    add capability data.viewer as viewer
    interface { panel "summary" { viewer } }
}
"#,
    )
    .expect("AIR parses");

    assert_eq!(
        validate_with(&document, &registry()),
        vec![ValidationError::MissingUiExtensionPoint {
            alias: "viewer".to_string(),
            panel: "summary".to_string(),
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

/// A base Workspace that binds `data.viewer` as `viewer`.
const BASE: &str = r#"
air 0.1;
workspace "sales-analysis" {
    capability data.viewer as viewer
}
"#;

#[test]
fn a_plan_panel_placing_a_base_alias_without_a_registered_extension_point_is_rejected() {
    let document = parse(
        r#"
air 0.1;
plan extend "sales-analysis" {
    interface { panel "summary" { viewer } }
}
"#,
    )
    .expect("AIR parses");
    let Declaration::Plan(plan) = document.declaration else {
        panic!("expected a plan");
    };

    // `viewer` is a base-workspace alias, so only the base half checks the
    // placement; the registry declares `data`, not `summary`, so it fails.
    assert_eq!(
        validate_plan_against_base(&plan, &base(BASE), &registry()),
        vec![ValidationError::MissingUiExtensionPoint {
            alias: "viewer".to_string(),
            panel: "summary".to_string(),
        }]
    );
}

#[test]
fn a_plan_panel_placing_a_base_alias_matching_a_registered_extension_point_validates() {
    let document = parse(
        r#"
air 0.1;
plan extend "sales-analysis" {
    interface { panel "data" { viewer } }
}
"#,
    )
    .expect("AIR parses");

    // The registry declares `data.viewer`'s `data` panel, so the base half
    // resolves the placement against the registered declaration.
    assert!(validate_plan_with_base(&document, &base(BASE), &registry()).is_empty());
}

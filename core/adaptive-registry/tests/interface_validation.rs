//! The registry-backed interface-composition check: Manifest → Registry → AIR
//! validation.
//!
//! A panel names a UI surface and binds a Capability to it; the Capability
//! declares the surfaces it can fill as UI extension points in its Manifest
//! (`docs/04-capability-model.md`, #99). The validator matches the two through the
//! [`CapabilityFacts`] seam, which the [`Registry`] implements, so an AIR
//! workspace is validated against the registered declarations.

use adaptive_ir::{CapabilityId as AirCapabilityId, ValidationError, parse, validate_with};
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

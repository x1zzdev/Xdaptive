//! The PoC registry experiment: Manifest → Registry → plan compilation.
//!
//! A `plan extend` is compiled by the compiler against a [`Registry`] built from
//! Manifests and the base Workspace's AIR source — validated against the base it
//! extends and then lowered to the resolved handles — and applied by the runtime
//! as a transaction (`docs/10-adaptation-transactions.md`). The Registry resolves
//! Capability IDs; the base Workspace resolves aliases
//! ([RFC 0006](../../docs/rfc/0006-capability-registry-resolution-surface.md)).
//! [`compile_plan`] composes the Registry's facts and resolver with the compiler's
//! pipeline, so the experiment calls one entry point.

use adaptive_core::{
    AdaptationPlan, CapabilityId, PlanOp, TaskGoal, Workspace, WorkspaceId, WorkspaceVersion,
};
use adaptive_ir::{CapabilityId as AirCapabilityId, Declaration, parse};
use adaptive_registry::{
    Manifest, PlanCompileError, PlanLowerError, ProvidedCapability, Registry, SoftwareIdentity,
    compile_plan,
};
use adaptive_workspace_runtime::{InProcessExecutor, StatePreservation, WorkspaceRuntime};

/// The base Workspace: it binds `csv.reader` as the alias `reader`.
const BASE: &str = r#"
air 0.1;

workspace "sales-analysis" {
    capability csv.reader as reader
}
"#;

/// A plan that adds two Capabilities and swaps the reader's implementation.
const PLAN: &str = r#"
air 0.1;

plan extend "sales-analysis" {
    add capability stats.correlation as corr
    add capability chart.scatter as scatter
    replace reader with csv.fast_reader
}
"#;

fn capability(id: &str) -> AirCapabilityId {
    AirCapabilityId::new(id.split('.').map(str::to_string).collect())
}

/// A registry providing the Capabilities the experiment needs.
fn registry() -> Registry {
    let mut registry = Registry::new();
    registry.register(Manifest::new(
        SoftwareIdentity::new("csv", "csv", "1.0.0"),
        vec![
            ProvidedCapability::new(capability("csv.reader"), "reads CSV"),
            ProvidedCapability::new(capability("csv.fast_reader"), "reads CSV fast"),
        ],
    ));
    registry.register(Manifest::new(
        SoftwareIdentity::new("stats", "stats", "1.0.0"),
        vec![ProvidedCapability::new(
            capability("stats.correlation"),
            "correlates two columns",
        )],
    ));
    registry.register(Manifest::new(
        SoftwareIdentity::new("chart", "chart", "1.0.0"),
        vec![ProvidedCapability::new(
            capability("chart.scatter"),
            "draws a scatter plot",
        )],
    ));
    registry
}

fn base_workspace() -> adaptive_ir::WorkspaceDecl {
    let document = parse(BASE).expect("AIR parses");
    let Declaration::Workspace(workspace) = document.declaration else {
        panic!("expected a workspace");
    };
    workspace
}

#[test]
fn a_manifest_backed_plan_lowers_and_commits_as_a_transaction() {
    let registry = registry();
    let base = base_workspace();
    let document = parse(PLAN).expect("AIR parses");

    // Handles follow registration order: csv.reader=1, csv.fast_reader=2,
    // stats.correlation=3, chart.scatter=4.
    let plan = compile_plan(&registry, &document, &base).expect("the plan compiles");
    assert_eq!(
        plan,
        AdaptationPlan::new(vec![
            PlanOp::Bind(CapabilityId::new(3)),
            PlanOp::Bind(CapabilityId::new(4)),
            PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(2),
            },
        ])
    );

    // The base workspace binds the reader (1); the transaction adds 3 and 4 and
    // swaps 1 for 2.
    let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));
    workspace.bind(CapabilityId::new(1));
    let mut runtime = WorkspaceRuntime::create(workspace, InProcessExecutor::new());
    runtime.initialize().expect("initialize succeeds");

    let bump = WorkspaceVersion {
        software: 1,
        ..WorkspaceVersion::default()
    };
    let outcome = runtime
        .adapt(&plan, bump, |_, _| StatePreservation::Migrated)
        .expect("the change commits");

    let bound: Vec<CapabilityId> = runtime
        .workspace()
        .capabilities
        .iter()
        .map(|binding| binding.capability)
        .collect();
    assert_eq!(
        bound,
        vec![
            CapabilityId::new(2),
            CapabilityId::new(3),
            CapabilityId::new(4)
        ]
    );
    assert_eq!(outcome.version.software, 1);
}

#[test]
fn an_unresolved_capability_is_reported_through_the_re_exported_error() {
    // A caller that only depends on the Registry matches the compile failure
    // without naming `adaptive-compiler`.
    let registry = registry();
    let base = base_workspace();
    let document = parse(
        r#"
air 0.1;
plan extend "sales-analysis" {
    add capability stats.missing as missing
}
"#,
    )
    .expect("AIR parses");

    let error = compile_plan(&registry, &document, &base).expect_err("the capability is absent");

    assert_eq!(
        error,
        PlanCompileError::Lower(PlanLowerError::UnknownCapability {
            capability: capability("stats.missing"),
        })
    );
}

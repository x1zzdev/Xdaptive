//! The PoC plan experiment: AIR plan → compiler lowering → runtime transaction.
//!
//! A `plan extend` is expressed in AIR, compiled by the compiler — validated
//! against the base Workspace it extends and then lowered to the runtime's
//! composition-change plan — and applied by the runtime as a transaction
//! (`docs/10-adaptation-transactions.md`). Identity resolution goes through the
//! resolver seam the Registry fills (#75); this test supplies its own resolver,
//! so the compiler never depends on a Registry implementation.

use std::collections::HashMap;

use adaptive_compiler::{PlanResolver, compile_plan};
use adaptive_core::{
    AdaptationPlan, CapabilityId, TaskGoal, Workspace, WorkspaceId, WorkspaceVersion,
};
use adaptive_ir::{
    CapabilityFacts, CapabilityId as AirCapabilityId, Declaration, WorkspaceDecl, parse,
};
use adaptive_workspace_runtime::{InProcessExecutor, WorkspaceRuntime};

/// A plan that adds two Capabilities and swaps the reader's implementation.
const AIR: &str = r#"
air 0.1;

plan extend "sales-analysis" {
    add capability stats.correlation as corr
    add capability chart.scatter as scatter
    replace reader with csv.fast_reader
}
"#;

/// The base Workspace the plan extends; it binds the `reader` alias the plan
/// `replace`s.
const BASE: &str = r#"
air 0.1;

workspace "sales-analysis" {
    capability csv.reader as reader
}
"#;

/// A `CapabilityFacts` stub: the plan places no panels, so the interface
/// composition check needs no registered UI extension points.
struct NoFacts;

impl CapabilityFacts for NoFacts {
    fn declares_panel(&self, _capability: &AirCapabilityId, _panel: &str) -> Option<bool> {
        None
    }
}

/// A resolver backed by fixed maps, standing in for the Registry (#75).
struct Registry {
    capabilities: HashMap<String, CapabilityId>,
    aliases: HashMap<String, CapabilityId>,
}

impl Registry {
    fn poc() -> Self {
        let capabilities = [
            ("stats.correlation", 2),
            ("chart.scatter", 3),
            ("csv.fast_reader", 4),
        ]
        .into_iter()
        .map(|(id, raw)| (id.to_string(), CapabilityId::new(raw)))
        .collect();
        let aliases = [("reader", 1)]
            .into_iter()
            .map(|(alias, raw)| (alias.to_string(), CapabilityId::new(raw)))
            .collect();
        Self {
            capabilities,
            aliases,
        }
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

/// The base Workspace in [`BASE`], parsed from AIR.
fn base() -> WorkspaceDecl {
    let document = parse(BASE).expect("AIR parses");
    let Declaration::Workspace(workspace) = document.declaration else {
        panic!("expected a workspace");
    };
    workspace
}

#[test]
fn an_air_plan_compiles_and_commits_as_a_transaction() {
    let document = parse(AIR).expect("AIR parses");
    let plan =
        compile_plan(&document, &base(), &NoFacts, &Registry::poc()).expect("the plan compiles");
    assert_eq!(
        plan,
        AdaptationPlan::new(vec![
            adaptive_core::PlanOp::Bind(CapabilityId::new(2)),
            adaptive_core::PlanOp::Bind(CapabilityId::new(3)),
            adaptive_core::PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(4),
            },
        ])
    );

    // The base workspace binds the reader (1); the transaction adds 2 and 3 and
    // swaps 1 for 4.
    let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));
    workspace.bind(CapabilityId::new(1));
    let mut runtime = WorkspaceRuntime::create(workspace, InProcessExecutor::new());
    runtime.initialize().expect("initialize succeeds");

    let bump = WorkspaceVersion {
        software: 1,
        ..WorkspaceVersion::default()
    };
    let version = runtime
        .adapt(&plan, bump, |_| true)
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
            CapabilityId::new(4),
            CapabilityId::new(2),
            CapabilityId::new(3)
        ]
    );
    assert_eq!(version.software, 1);
}

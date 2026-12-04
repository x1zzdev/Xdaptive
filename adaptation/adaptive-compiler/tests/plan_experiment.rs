//! The PoC plan experiment: AIR plan → compiler lowering → runtime transaction.
//!
//! A `plan extend` is expressed in AIR, compiled by the compiler — validated
//! against the base Workspace it extends and then lowered to the runtime's
//! composition-change plan — and applied by the runtime as a transaction
//! (`docs/10-adaptation-transactions.md`). Identity resolution goes through the
//! resolver seam the Registry fills (#75); this test supplies its own resolver,
//! so the compiler never depends on a Registry implementation.
//!
//! The plan exercises every composition change a plan can express: a binding, a
//! replacement, connections, an interface panel and a state migration.

use std::collections::HashMap;

use adaptive_compiler::{PlanResolver, compile_plan};
use adaptive_core::{
    AdaptationPlan, CapabilityId, Connection, InterfacePanel, Migration, Passing, PlanOp, Port,
    TaskGoal, Workspace, WorkspaceId, WorkspaceVersion,
};
use adaptive_ir::{
    CapabilityFacts, CapabilityId as AirCapabilityId, Declaration, WorkspaceDecl, parse,
};
use adaptive_workspace_runtime::{InProcessExecutor, StatePreservation, WorkspaceRuntime};

/// A plan that adds two Capabilities, swaps the reader's implementation,
/// connects them, adds a panel and migrates the reader's state.
const AIR: &str = r#"
air 0.1;

plan extend "sales-analysis" {
    add capability stats.correlation as corr
    add capability chart.scatter as scatter
    replace reader with csv.fast_reader

    connect reader.rows -> corr.input
    connect corr.result -> scatter.input

    interface {
        panel "correlation" { scatter }
    }

    migrate reader -> reader by re-derive
}
"#;

/// The base Workspace the plan extends; it binds the `reader` alias the plan
/// `replace`s and `migrate`s.
const BASE: &str = r#"
air 0.1;

workspace "sales-analysis" {
    capability csv.reader as reader
}
"#;

/// A `CapabilityFacts` stub: the plan places no checked panels, so the interface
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

    // `reader` is replaced, so a `connect reader.*` resolves to the replacement
    // (4), while the migration's from-end is the base's reader (1) and its
    // to-end is the replacement (4).
    assert_eq!(
        plan,
        AdaptationPlan::new(vec![
            PlanOp::Bind(CapabilityId::new(2)),
            PlanOp::Bind(CapabilityId::new(3)),
            PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(4),
            },
            PlanOp::Connect(Connection::new(
                Port::new(CapabilityId::new(4), "rows"),
                Port::new(CapabilityId::new(2), "input"),
                Passing::Value,
            )),
            PlanOp::Connect(Connection::new(
                Port::new(CapabilityId::new(2), "result"),
                Port::new(CapabilityId::new(3), "input"),
                Passing::Value,
            )),
            PlanOp::AddPanel(InterfacePanel::new(
                "correlation",
                vec![CapabilityId::new(3)]
            )),
            PlanOp::Migrate(Migration::new(
                CapabilityId::new(1),
                CapabilityId::new(4),
                true,
            )),
        ])
    );

    // The base workspace binds the reader (1); the transaction adds 2 and 3,
    // swaps 1 for 4, records the connections and the panel, and validates the
    // migration.
    let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));
    workspace.bind(CapabilityId::new(1));
    let mut runtime = WorkspaceRuntime::create(workspace, InProcessExecutor::new());
    runtime.initialize().expect("initialize succeeds");

    let bump = WorkspaceVersion {
        software: 1,
        ..WorkspaceVersion::default()
    };
    let outcome = runtime
        .adapt(&plan, bump, |_candidate, migrations| {
            // The compiler lowered the AIR `migrate reader -> reader by
            // re-derive`, and the runtime hands the validated declaration to the
            // test step as the state owner's instruction.
            assert_eq!(
                migrations,
                &[Migration::new(
                    CapabilityId::new(1),
                    CapabilityId::new(4),
                    true,
                )]
            );
            // The declaration selects the re-derivation path (step 2).
            StatePreservation::ReDerived
        })
        .expect("the change commits");

    let committed = runtime.workspace();
    let bound: Vec<CapabilityId> = committed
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
    assert_eq!(committed.connections.len(), 2);
    assert_eq!(committed.interface.len(), 1);
    assert_eq!(committed.interface[0].name, "correlation");
    assert_eq!(
        committed.interface[0].capabilities,
        vec![CapabilityId::new(3)]
    );
    assert_eq!(outcome.version.software, 1);
    assert_eq!(outcome.state, StatePreservation::ReDerived);
}

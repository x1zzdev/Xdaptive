//! The PoC adaptation verification (`docs/13-poc.md`, success criteria 3 and 5).
//!
//! The Workspace runtime applies a change as a transaction whose step 5 is a
//! **test** of the staged environment (`docs/10-adaptation-transactions.md`).
//! This test connects that step to the three-step state policy
//! (`docs/07-execution-model.md`) and the two-layer consistency rule of
//! [RFC 0002](../../docs/rfc/0002-stage0-execution-contract.md):
//!
//! 1. the state is carried across the change — migrated directly, or re-derived
//!    from the original input;
//! 2. the numerical result after the change is equivalent to the result before it;
//! 3. the migrated or re-derived state passes the state-integrity layer;
//!
//! and the change commits only when the test accepts it. A change whose state
//! cannot be preserved is rejected and rolled back, so the Workspace stays at its
//! previous version and composition (success criterion 5).
//!
//! The AIR and compiler steps of the full experiment are exercised by their own
//! crates; here the data-processing Capability is the reference engine, and the
//! transaction's `test` closure is where the PoC plugs its verification. The
//! swap plan carries a `migrate` declaration, and the test step carries the state
//! along the **validated** instruction the runtime hands it rather than reading
//! the plan back out. It returns the three-step policy's outcome — `Migrated`,
//! `ReDerived`, or `Rejected` — so the runtime, not the caller, owns the
//! commit-or-reject decision.

use adaptive_core::{
    AdaptationPlan, CapabilityId, Migration, PlanOp, TaskGoal, Workspace, WorkspaceId,
    WorkspaceVersion,
};
use adaptive_data_engine::{Engine, Table, Tolerance, state_preserved, statistics_equivalent};
use adaptive_workspace_runtime::{
    AdaptError, InProcessExecutor, StatePreservation, WorkspaceRuntime,
};

/// A table with a spread in both columns, so the statistics are non-trivial and
/// a dropped or duplicated row changes the result.
const CSV: &str = "x,y\n1,2\n2,4\n3,6\n4,8\n5,10\n6,12\n";

/// The handle of the running data-processing Capability.
const RUNNING: CapabilityId = CapabilityId::new(1);
/// The handle of the replacement Capability.
const REPLACEMENT: CapabilityId = CapabilityId::new(2);

/// The data-processing Capability: an engine over the columns `x` and `y`.
fn engine() -> Engine {
    let table = Table::parse(CSV).expect("table parses");
    Engine::new(table, "x", "y").expect("columns exist")
}

/// A runtime whose Workspace binds the running data-processing Capability and is
/// configured, so a change may be applied.
fn runtime() -> WorkspaceRuntime<InProcessExecutor> {
    let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse correlation"));
    workspace.bind(RUNNING);
    let mut runtime = WorkspaceRuntime::create(workspace, InProcessExecutor::new());
    runtime.initialize().expect("initialize succeeds");
    runtime
}

/// The change plan: replace the running Capability with the replacement and
/// declare the state migration the change requires.
///
/// The `migrate` declaration names the state crossing from the running Capability
/// to its replacement, and `re_derive` selects the state policy — move the state
/// across directly, or rebuild it from the original input. The runtime validates
/// the declaration against the composition and hands it to the test step as the
/// state owner's instruction ([07-execution-model.md](../../docs/07-execution-model.md));
/// the test reads the path from that instruction, not from the plan.
fn swap_plan(re_derive: bool) -> AdaptationPlan {
    AdaptationPlan::new(vec![
        PlanOp::Replace {
            from: RUNNING,
            to: REPLACEMENT,
        },
        PlanOp::Migrate(Migration::new(RUNNING, REPLACEMENT, re_derive)),
    ])
}

/// Carries the state into a fresh replacement, following the validated migration
/// instruction the runtime handed the test step.
///
/// The instruction's `to` end names the Capability the state crosses into and its
/// `re_derive` flag selects the policy (step 1 or 2 of the three-step policy),
/// so the state owner performs the move the runtime validated instead of reading
/// the plan back out.
fn carry_state(snapshot: adaptive_data_engine::EngineState, migration: &Migration) -> Engine {
    assert_eq!(migration.from, RUNNING, "the instruction names the source");
    assert_eq!(
        migration.to, REPLACEMENT,
        "the instruction names the target"
    );

    let mut replacement = engine();
    if migration.re_derive {
        replacement
            .re_derive(snapshot.position)
            .expect("re-derive succeeds");
    } else {
        replacement.set_state(snapshot);
    }
    replacement
}

/// The version increment the change applies at commit: one software version.
fn bump() -> WorkspaceVersion {
    WorkspaceVersion {
        software: 1,
        ..WorkspaceVersion::default()
    }
}

/// Runs the reference engine to completion and returns the result before the
/// change.
fn reference_result() -> adaptive_data_engine::Statistics {
    let mut original = engine();
    original.run().expect("run succeeds");
    original.statistics()
}

/// The state of a running Capability stopped two rows into the pass.
fn running_state() -> adaptive_data_engine::EngineState {
    let mut running = engine();
    running.step().expect("step succeeds");
    running.step().expect("step succeeds");
    *running.state()
}

#[test]
fn a_migrated_swap_passes_both_layers_and_commits() {
    // Success criterion 3, migration path: the state crosses directly into the
    // replacement, and both layers accept it.
    let before = reference_result();
    let snapshot = running_state();

    let mut runtime = runtime();
    let outcome = runtime
        .adapt(&swap_plan(false), bump(), |_candidate, migrations| {
            // 6. The state owner follows the validated instruction the runtime
            // handed the test step: move the state across directly (step 1 of
            // the three-step policy).
            let migration = migrations
                .first()
                .expect("the runtime hands the validated migration to the test step");
            let mut replacement = carry_state(snapshot, migration);

            // 7a. State integrity: the migrated state preserves the snapshot.
            let integrity = state_preserved(&snapshot, replacement.state(), Tolerance::POC);

            // 7b. Numerical equivalence: the resumed result matches the reference.
            replacement.run().expect("run succeeds");
            let after = replacement.statistics();
            let equivalent = statistics_equivalent(&before, &after, Tolerance::POC);

            // The test step reports the policy outcome, not a bare pass/fail:
            // step 1 preserved the state, or the change is rejected (step 3).
            if integrity && equivalent {
                StatePreservation::Migrated
            } else {
                StatePreservation::Rejected
            }
        })
        .expect("the swap passes both layers");

    // The commit applied the version increment and the composition change.
    assert_eq!(outcome.version, bump());
    assert_eq!(outcome.state, StatePreservation::Migrated);
    assert_eq!(runtime.workspace().version, bump());
    assert_eq!(runtime.workspace().capabilities[0].capability, REPLACEMENT);
}

#[test]
fn a_re_derived_swap_passes_both_layers_and_commits() {
    // Success criterion 3, re-derivation path: the replacement cannot accept the
    // snapshot, so it rebuilds the state from the original input instead (step 2
    // of the three-step policy).
    let before = reference_result();
    let snapshot = running_state();

    let mut runtime = runtime();
    let outcome = runtime
        .adapt(&swap_plan(true), bump(), |_candidate, migrations| {
            // 6. The instruction's `re_derive` flag selects the rebuild path
            // (step 2 of the three-step policy).
            let migration = migrations
                .first()
                .expect("the runtime hands the validated migration to the test step");
            let mut replacement = carry_state(snapshot, migration);

            // Re-derivation recomputes the accumulators, so the state layer
            // compares them semantically, never bitwise (RFC 0002).
            let integrity = state_preserved(&snapshot, replacement.state(), Tolerance::POC);

            replacement.run().expect("run succeeds");
            let after = replacement.statistics();
            let equivalent = statistics_equivalent(&before, &after, Tolerance::POC);

            // Step 2 preserved the state; a failure would be step 3 (reject).
            if integrity && equivalent {
                StatePreservation::ReDerived
            } else {
                StatePreservation::Rejected
            }
        })
        .expect("the re-derived swap passes both layers");

    assert_eq!(outcome.version, bump());
    assert_eq!(outcome.state, StatePreservation::ReDerived);
    assert_eq!(runtime.workspace().capabilities[0].capability, REPLACEMENT);
}

#[test]
fn a_change_that_loses_state_is_rejected_and_rolled_back() {
    // Success criterion 5: a change whose migration cannot preserve the state is
    // rejected by the state-integrity layer (step 3 of the policy) and the
    // transaction rolls back, leaving the Workspace at its previous version and
    // composition.
    let snapshot = running_state();

    let mut runtime = runtime();
    let previous = runtime.workspace().version;

    let error = runtime
        .adapt(&swap_plan(false), bump(), |_candidate, _migrations| {
            // A migration that advances the position without recording the
            // observation breaks the `position == count` invariant, so the state
            // layer reports it as unpreserved and the test step rejects the change
            // (step 3 of the policy).
            let mut dropped = snapshot;
            dropped.position += 1;
            if state_preserved(&snapshot, &dropped, Tolerance::POC) {
                StatePreservation::Migrated
            } else {
                StatePreservation::Rejected
            }
        })
        .expect_err("the state layer rejects the lossy migration");

    assert_eq!(error, AdaptError::TestFailed);
    // The Workspace is untouched: same version, same composition.
    assert_eq!(runtime.workspace().version, previous);
    assert_eq!(runtime.workspace().capabilities[0].capability, RUNNING);
}

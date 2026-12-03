//! The PoC minimal experiment (`docs/13-poc.md`).
//!
//! The hypothesis is that the OS can replace a running data-processing
//! Capability while preserving the task state and the result. This test walks
//! the experiment at the boundary the Stage 0 reference engine implements:
//! declare the Capability, run it, replace it mid-pass, migrate the state, and
//! verify the outcome with **both** layers of the RFC 0002 consistency rule.
//!
//! The AIR and compiler steps of the full experiment are exercised by their own
//! crates; the compiler that lowers AIR to a bytecode module is a later unit, so
//! the reference engine is the execution module here.

use adaptive_data_engine::{Engine, Table, Tolerance, state_preserved, statistics_equivalent};

/// A table with a spread in both columns, so the statistics are non-trivial and
/// a dropped or duplicated row changes the result.
const CSV: &str = "x,y\n1,2\n2,4\n3,6\n4,8\n5,10\n6,12\n";

/// The data-processing Capability: an engine over the columns `x` and `y`.
fn engine() -> Engine {
    let table = Table::parse(CSV).expect("table parses");
    Engine::new(table, "x", "y").expect("columns exist")
}

#[test]
fn the_swap_preserves_state_and_result() {
    // 1. Declare the Capability (the engine over `x` and `y`), and 4. run it in
    //    the runtime: run to completion for the reference result.
    let mut original = engine();
    original.run().expect("run succeeds");
    let before = original.statistics();

    // 5. Replace the Capability while it is running: a second engine starts
    //    mid-pass, so the state must be migrated rather than recomputed from
    //    scratch.
    let mut running = engine();
    running.step().expect("step succeeds");
    running.step().expect("step succeeds");
    let snapshot = *running.state();

    // 6. Migrate the state: the replacement resumes at the restored position and
    //    never re-reads a consumed row.
    let mut replacement = engine();
    replacement.set_state(snapshot);

    // 7a. State integrity: the migrated state preserves the snapshot.
    assert!(state_preserved(
        &snapshot,
        replacement.state(),
        Tolerance::POC
    ));

    // 7b. Numerical equivalence: the resumed result matches the reference.
    replacement.run().expect("run succeeds");
    let after = replacement.statistics();
    assert!(statistics_equivalent(&before, &after, Tolerance::POC));

    // The final states agree, so no row was read twice or skipped.
    assert!(state_preserved(
        original.state(),
        replacement.state(),
        Tolerance::POC
    ));
}

#[test]
fn the_re_derive_swap_preserves_state_and_result() {
    // The reference result over the whole table.
    let mut original = engine();
    original.run().expect("run succeeds");
    let before = original.statistics();

    // The original Capability is running mid-pass.
    let mut running = engine();
    running.step().expect("step succeeds");
    running.step().expect("step succeeds");
    let snapshot = *running.state();

    // The replacement cannot accept the migrated snapshot, so it re-derives the
    // state from the original input instead (the second step of the three-step
    // policy, docs/07-execution-model.md).
    let mut replacement = engine();
    replacement
        .re_derive(snapshot.position)
        .expect("re-derive succeeds");

    // 7a. State integrity: the re-derived state preserves the snapshot within
    //     tolerance. Re-derivation is compared semantically, never bitwise.
    assert!(state_preserved(
        &snapshot,
        replacement.state(),
        Tolerance::POC
    ));

    // 7b. Numerical equivalence: the resumed result matches the reference.
    replacement.run().expect("run succeeds");
    let after = replacement.statistics();
    assert!(statistics_equivalent(&before, &after, Tolerance::POC));

    assert!(state_preserved(
        original.state(),
        replacement.state(),
        Tolerance::POC
    ));
}

#[test]
fn a_migration_that_drops_a_row_is_rejected_by_the_state_layer() {
    let mut running = engine();
    running.step().expect("step succeeds");
    let snapshot = *running.state();

    // A migration that advances the position without recording the observation
    // breaks the `position == count` invariant.
    let mut dropped = snapshot;
    dropped.position += 1;

    assert!(!state_preserved(&snapshot, &dropped, Tolerance::POC));
}

#[test]
fn a_divergent_state_is_rejected_even_though_the_invariant_holds() {
    let mut running = engine();
    running.step().expect("step succeeds");
    let snapshot = *running.state();

    // A different observation keeps the invariant intact but moves the
    // accumulator beyond tolerance, so the semantic half of the state layer
    // rejects it.
    let mut drifted = snapshot;
    drifted.record(999.0, 999.0);

    assert!(drifted.is_structurally_valid());
    assert!(!state_preserved(&snapshot, &drifted, Tolerance::POC));
}

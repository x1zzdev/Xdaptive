//! Semantic equivalence of a re-derived state (RFC 0002, `docs/13-poc.md`).
//!
//! The state-integrity layer of the two-layer rule compares a re-derived state
//! **semantically, never bitwise**: recomputing a floating-point accumulation
//! state may change its exact bits while preserving the statistics it carries.
//! The existing tests fix that rule with a perturbed observation; these fix it
//! with two *legitimate* re-derivations — the same observations consumed in a
//! different accumulation order and produced by a different implementation — so
//! tightening the comparison to bitwise equality fails here.
//!
//! The cases are deliberately chosen so the two states are **provably not**
//! bitwise equal (the tests assert `assert_ne!` first). A tolerance-only check
//! that happened to see identical bits would not exercise the rule.

use adaptive_data_engine::{Engine, Table, Tolerance, state_preserved, statistics_equivalent};

/// Paired observations with decimal values, so summation is not associative in
/// binary floating point and a different accumulation order changes the low bits
/// of the accumulators.
const ROWS: [(f64, f64); 8] = [
    (0.1, 0.2),
    (0.3, 0.4),
    (0.5, 0.6),
    (0.7, 0.8),
    (0.9, 1.0),
    (1.1, 1.2),
    (1.3, 1.4),
    (1.5, 1.6),
];

/// Builds an engine over the given rows, in the given order.
fn engine_from_rows(rows: &[(f64, f64)]) -> Engine {
    let mut csv = String::from("x,y\n");
    for (x, y) in rows {
        csv.push_str(&format!("{x},{y}\n"));
    }
    let table = Table::parse(&csv).expect("table parses");
    Engine::new(table, "x", "y").expect("columns exist")
}

/// The observations reordered so the same prefix is consumed in reverse.
fn reversed(rows: &[(f64, f64)]) -> Vec<(f64, f64)> {
    rows.iter().rev().copied().collect()
}

#[test]
fn a_different_accumulation_order_is_bitwise_different_but_equivalent() {
    // The reference: the consumed prefix replayed in the original order.
    let mut reference = engine_from_rows(&ROWS);
    reference.re_derive(ROWS.len()).expect("re-derive succeeds");
    let snapshot = *reference.state();

    // The candidate: a replacement implementation that consumed the same prefix
    // in reverse order. It holds the same observations, so the state must be
    // semantically equivalent, but its floating-point path differs bitwise.
    let reordered = reversed(&ROWS);
    let mut candidate = engine_from_rows(&reordered);
    candidate
        .re_derive(reordered.len())
        .expect("re-derive succeeds");
    let candidate_state = *candidate.state();

    // The integer position and count are compared exactly, so they must agree.
    assert_eq!(snapshot.position, candidate_state.position);
    assert_eq!(
        snapshot.statistics.count(),
        candidate_state.statistics.count()
    );

    // The floating-point accumulation differs bitwise...
    assert_ne!(
        snapshot, candidate_state,
        "a different accumulation order must change the exact bits"
    );

    // ...yet the state layer accepts it: re-derivation is semantic, not bitwise.
    assert!(candidate_state.is_structurally_valid());
    assert!(state_preserved(&snapshot, &candidate_state, Tolerance::POC));
}

#[test]
fn a_reordered_re_derive_resumes_to_the_same_result() {
    // The reference result over the whole table.
    let mut reference = engine_from_rows(&ROWS);
    reference.run().expect("run succeeds");
    let before = reference.statistics();

    // A replacement that re-derives the consumed prefix in reverse order, then
    // resumes the remaining rows in the original order.
    let prefix = 5;
    let mut candidate_rows = reversed(&ROWS[..prefix]);
    candidate_rows.extend_from_slice(&ROWS[prefix..]);
    let mut candidate = engine_from_rows(&candidate_rows);
    candidate.re_derive(prefix).expect("re-derive succeeds");
    candidate.run().expect("run succeeds");
    let after = candidate.statistics();

    // Both layers of the rule hold despite the different accumulation order.
    assert!(state_preserved(
        reference.state(),
        candidate.state(),
        Tolerance::POC
    ));
    assert!(statistics_equivalent(&before, &after, Tolerance::POC));
}

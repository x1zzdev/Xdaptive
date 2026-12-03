//! The two-layer consistency rule of [RFC 0002].
//!
//! A Capability swap is not verified by "the program still runs". RFC 0002 fixes
//! that it MUST pass two independent layers, and **both MUST pass**
//! (`docs/13-poc.md`):
//!
//! 1. **Numerical result equivalence** — the result before and after the swap is
//!    equal within an absolute and a relative tolerance
//!    ([`Tolerance::equivalent`], [`statistics_equivalent`]).
//! 2. **State integrity** — the migrated state is validated against its
//!    representation: bitwise equality where the representation permits it, and
//!    structural or semantic validation otherwise ([`state_preserved`]).
//!
//! The layers catch different faults: a tolerance-only check can pass when a
//! datum was dropped but the final number happened to match, and a bitwise-only
//! check can fail on a correct recomputation. A single "close enough" number is
//! therefore not a measurement of state preservation (`docs/14-evaluation.md`).
//!
//! [RFC 0002]: ../../../docs/rfc/0002-stage0-execution-contract.md

use crate::engine::Statistics;
use crate::state::EngineState;

/// The absolute and relative tolerances of the numerical equivalence layer.
///
/// RFC 0002 fixes `eps_abs = 1e-12` and `eps_rel = 1e-9` as the PoC defaults
/// ([`Tolerance::POC`]). They are PoC defaults, not a permanent standard for all
/// data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// The absolute tolerance.
    pub eps_abs: f64,
    /// The relative tolerance.
    pub eps_rel: f64,
}

impl Tolerance {
    /// The PoC defaults from RFC 0002.
    pub const POC: Self = Self {
        eps_abs: 1e-12,
        eps_rel: 1e-9,
    };

    /// Whether `a` and `b` are equivalent:
    ///
    /// ```text
    /// |a - b| <= eps_abs + eps_rel * max(|a|, |b|)
    /// ```
    ///
    /// Both terms are needed: a relative-only test breaks near zero, and an
    /// absolute-only test breaks for large magnitudes.
    #[must_use]
    pub fn equivalent(self, a: f64, b: f64) -> bool {
        (a - b).abs() <= self.eps_abs + self.eps_rel * a.abs().max(b.abs())
    }
}

/// The numerical layer: whether two results are equivalent within `tolerance`.
///
/// Every reported statistic is compared; the layer passes only when all of them
/// are equivalent.
#[must_use]
pub fn statistics_equivalent(
    before: &Statistics,
    after: &Statistics,
    tolerance: Tolerance,
) -> bool {
    tolerance.equivalent(before.mean_x, after.mean_x)
        && tolerance.equivalent(before.mean_y, after.mean_y)
        && tolerance.equivalent(before.variance_x, after.variance_x)
        && tolerance.equivalent(before.variance_y, after.variance_y)
        && tolerance.equivalent(before.correlation, after.correlation)
}

/// The state-integrity layer: whether `candidate` preserves `snapshot`'s state.
///
/// `candidate` is the state a swap produced — migrated directly into the new
/// Capability or re-derived from the original input. It MUST be structurally
/// valid — the `position == count` invariant holds and every accumulator is
/// finite — and MUST be equivalent to the snapshot within `tolerance`. The
/// engine's state is a floating-point accumulation state, whose exact bits may
/// differ when it is re-derived rather than copied, so the accumulators are
/// compared within `tolerance` while the integer position and count are
/// compared exactly (RFC 0002).
#[must_use]
pub fn state_preserved(
    snapshot: &EngineState,
    candidate: &EngineState,
    tolerance: Tolerance,
) -> bool {
    candidate.is_structurally_valid() && candidate.equivalent_to(snapshot, tolerance)
}

#[cfg(test)]
mod tests {
    use super::{Tolerance, state_preserved, statistics_equivalent};
    use crate::engine::Statistics;
    use crate::state::EngineState;

    fn statistics() -> Statistics {
        Statistics {
            mean_x: 1.0,
            mean_y: 2.0,
            variance_x: 3.0,
            variance_y: 4.0,
            correlation: 0.5,
        }
    }

    #[test]
    fn tolerance_uses_both_absolute_and_relative_terms() {
        let tolerance = Tolerance::POC;

        // Near zero the absolute term dominates.
        assert!(tolerance.equivalent(0.0, 1e-13));
        assert!(!tolerance.equivalent(0.0, 1e-11));

        // For large magnitudes the relative term dominates.
        assert!(tolerance.equivalent(1e6, 1e6 + 1e-4));
        assert!(!tolerance.equivalent(1e6, 1e6 + 1e-2));
    }

    #[test]
    fn identical_statistics_are_equivalent() {
        assert!(statistics_equivalent(
            &statistics(),
            &statistics(),
            Tolerance::POC
        ));
    }

    #[test]
    fn a_divergent_statistic_is_rejected() {
        let before = statistics();
        let mut after = before;
        after.correlation = 0.5 + 1e-6;
        assert!(!statistics_equivalent(&before, &after, Tolerance::POC));
    }

    #[test]
    fn an_empty_migrated_state_preserves_an_empty_snapshot() {
        let snapshot = EngineState::new();
        assert!(state_preserved(&snapshot, &snapshot, Tolerance::POC));
    }

    #[test]
    fn a_dropped_observation_breaks_state_integrity() {
        let mut snapshot = EngineState::new();
        snapshot.record(1.0, 2.0);

        // Advancing the position without recording the observation breaks the
        // `position == count` invariant.
        let mut dropped = snapshot;
        dropped.position += 1;
        assert!(!state_preserved(&snapshot, &dropped, Tolerance::POC));
    }

    #[test]
    fn a_structurally_valid_but_divergent_state_is_rejected() {
        let mut snapshot = EngineState::new();
        snapshot.record(1.0, 2.0);

        // A different observation keeps the invariant intact but moves the
        // accumulator beyond tolerance.
        let mut drifted = snapshot;
        drifted.record(999.0, 999.0);
        assert!(drifted.is_structurally_valid());
        assert!(!state_preserved(&snapshot, &drifted, Tolerance::POC));
    }

    #[test]
    fn a_state_within_tolerance_is_accepted_even_when_not_bitwise_equal() {
        let mut snapshot = EngineState::new();
        snapshot.record(1.0, 2.0);
        snapshot.record(2.0, 4.0);

        // A re-derived state recomputes the floating-point accumulators, so its
        // exact bits may differ. The state layer is semantic, not bitwise: it
        // accepts a difference within tolerance.
        let mut rederived = EngineState::new();
        rederived.record(1.0, 2.0);
        rederived.record(2.0 + 1e-15, 4.0);

        assert_ne!(snapshot, rederived);
        assert!(state_preserved(&snapshot, &rederived, Tolerance::POC));
    }
}

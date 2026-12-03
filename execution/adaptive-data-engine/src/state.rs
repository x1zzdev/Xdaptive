//! The resumable processing state.
//!
//! The state is the seam the Workspace runtime moves when a Capability is
//! replaced (`docs/07-execution-model.md`, `docs/13-poc.md`): it holds the
//! **processing position** — the index of the next row to consume — and the
//! **accumulated statistics** over the rows already consumed. It is plain data,
//! so a snapshot is a copy and a restore is an assignment.

use crate::stats::Covariance;
use crate::verification::Tolerance;

/// The data engine's processing state.
///
/// The invariant is `position == statistics.count()`: every consumed row adds
/// one paired observation. A migrated state preserves the position and the
/// accumulators so the engine can resume without re-reading the input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineState {
    /// The index of the next row to consume.
    pub position: usize,
    /// The accumulated statistics over the rows already consumed.
    pub statistics: Covariance,
}

impl EngineState {
    /// Creates an empty state at position zero.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            position: 0,
            statistics: Covariance::new(),
        }
    }

    /// Records one paired observation and advances the position by one row.
    pub fn record(&mut self, x: f64, y: f64) {
        self.statistics.push(x, y);
        self.position += 1;
    }

    /// Whether the state satisfies its representation's invariant.
    ///
    /// The invariant is `position == statistics.count()`: every consumed row
    /// adds one paired observation, so a migrated state that breaks it has lost
    /// or duplicated an observation. Every accumulator must also be finite.
    /// This is the structural half of the state-integrity rule (RFC 0002).
    #[must_use]
    pub fn is_structurally_valid(&self) -> bool {
        self.position as u64 == self.statistics.count() && self.statistics.is_finite()
    }

    /// Whether `self` and `other` carry the same state within `tolerance`.
    ///
    /// The position is compared exactly; the accumulated statistics as the
    /// floating-point state they are (RFC 0002, `docs/13-poc.md`).
    #[must_use]
    pub fn equivalent_to(&self, other: &Self, tolerance: Tolerance) -> bool {
        self.position == other.position
            && self.statistics.equivalent_to(&other.statistics, tolerance)
    }
}

#[cfg(test)]
mod tests {
    use super::EngineState;

    #[test]
    fn a_new_state_is_empty() {
        let state = EngineState::new();
        assert_eq!(state.position, 0);
        assert_eq!(state.statistics.count(), 0);
    }

    #[test]
    fn recording_keeps_position_and_count_in_step() {
        let mut state = EngineState::new();
        state.record(1.0, 2.0);
        state.record(3.0, 4.0);
        assert_eq!(state.position, 2);
        assert_eq!(state.statistics.count(), 2);
    }
}

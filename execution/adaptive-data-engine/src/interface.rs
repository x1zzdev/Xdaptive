//! The data-engine interface and its opaque state boundary.
//!
//! The Workspace runtime drives a data-processing Capability through a single
//! trait, [`DataEngine`], so an external engine (Polars, Arrow) can be connected
//! as a Capability later without the runtime learning the engine's internals
//! (`docs/13-poc.md`). The interface exposes what the OS needs and nothing more:
//!
//! - an incremental [`DataEngine::step`] over the rows;
//! - a [`Statistics`] result (mean, variance, correlation);
//! - an **opaque state boundary** — [`DataEngine::get_state`] returns a snapshot
//!   and [`DataEngine::set_state`] restores one, and the runtime moves that
//!   snapshot without inspecting it (`docs/07-execution-model.md`).
//!
//! The trait's [`State`](DataEngine::State) and [`Error`](DataEngine::Error) are
//! associated types, so each engine carries its own state representation and its
//! own faults and the runtime stays generic over both. The reference engine's
//! state is the plain-data [`EngineState`], so a snapshot is a copy; an external
//! engine MAY use an opaque handle instead.

use crate::engine::{Engine, EngineError, Statistics};
use crate::state::EngineState;

/// The interface the Workspace runtime drives a data-processing Capability
/// through.
///
/// The runtime depends only on this trait, never on a concrete engine, so a
/// reference engine and an external engine (Polars, Arrow) are interchangeable
/// (`docs/13-poc.md`). The state is **opaque** to the runtime: the runtime
/// snapshots it with [`get_state`](DataEngine::get_state) and restores it with
/// [`set_state`](DataEngine::set_state), but never reads its fields
/// (`docs/07-execution-model.md`).
pub trait DataEngine {
    /// The processing state, opaque to the runtime.
    ///
    /// A snapshot is produced by [`get_state`](DataEngine::get_state) and
    /// consumed by [`set_state`](DataEngine::set_state). The runtime treats it as
    /// a value it can move, not a structure it can inspect.
    type State;

    /// The reason a row could not be processed.
    ///
    /// Each engine reports its own faults, so the runtime is not coupled to one
    /// engine's error vocabulary.
    type Error;

    /// Consumes the next row and updates the state.
    ///
    /// Returns `true` when a row was consumed, and `false` once the input is
    /// exhausted. A row that cannot be read leaves the state unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`Error`](DataEngine::Error) when the row cannot be processed.
    fn step(&mut self) -> Result<bool, Self::Error>;

    /// The statistics accumulated so far.
    fn statistics(&self) -> Statistics;

    /// Returns a snapshot of the processing state.
    ///
    /// The runtime moves the returned value without inspecting it.
    fn get_state(&self) -> Self::State;

    /// Restores a processing state, for example a migrated snapshot.
    ///
    /// Processing then resumes at the restored position, so the engine never
    /// re-reads a consumed row.
    fn set_state(&mut self, state: Self::State);
}

impl DataEngine for Engine {
    type State = EngineState;
    type Error = EngineError;

    fn step(&mut self) -> Result<bool, Self::Error> {
        Engine::step(self)
    }

    fn statistics(&self) -> Statistics {
        Engine::statistics(self)
    }

    fn get_state(&self) -> Self::State {
        *Engine::state(self)
    }

    fn set_state(&mut self, state: Self::State) {
        Engine::set_state(self, state);
    }
}

#[cfg(test)]
mod tests {
    use core::convert::Infallible;

    use super::DataEngine;
    use crate::csv::Table;
    use crate::engine::{Engine, Statistics};

    /// A driver that depends only on the trait, never on a concrete engine. It
    /// is the shape the Workspace runtime uses.
    fn drain<E: DataEngine>(engine: &mut E) -> Result<(), E::Error> {
        while engine.step()? {}
        Ok(())
    }

    /// The runtime's swap: snapshot a running engine's state and restore it into
    /// a replacement, without inspecting the state.
    fn swap<E: DataEngine>(running: &E, replacement: &mut E) {
        let snapshot = running.get_state();
        replacement.set_state(snapshot);
    }

    fn engine() -> Engine {
        let table = Table::parse("x,y\n1,2\n2,4\n3,6\n").expect("table parses");
        Engine::new(table, "x", "y").expect("columns exist")
    }

    #[test]
    fn the_reference_engine_drives_through_the_trait() {
        let mut engine = engine();
        drain(&mut engine).expect("drain succeeds");
        assert_eq!(engine.statistics().mean_x, 2.0);
    }

    #[test]
    fn the_runtime_swaps_state_through_the_opaque_boundary() {
        let mut running = engine();
        running.step().expect("step succeeds");

        let mut replacement = engine();
        swap(&running, &mut replacement);
        drain(&mut replacement).expect("drain succeeds");

        let mut expected = engine();
        drain(&mut expected).expect("drain succeeds");
        assert_eq!(replacement.statistics(), expected.statistics());
    }

    /// A second engine whose state is an opaque handle, not plain data. It proves
    /// the interface generalizes to an external engine (`docs/13-poc.md`).
    struct OpaqueEngine {
        state: OpaqueState,
        total: usize,
    }

    /// The opaque engine's state: the runtime moves it but never reads its field.
    struct OpaqueState {
        consumed: usize,
    }

    impl OpaqueEngine {
        fn new(total: usize) -> Self {
            Self {
                state: OpaqueState { consumed: 0 },
                total,
            }
        }
    }

    impl DataEngine for OpaqueEngine {
        type State = OpaqueState;
        type Error = Infallible;

        fn step(&mut self) -> Result<bool, Self::Error> {
            if self.state.consumed >= self.total {
                return Ok(false);
            }
            self.state.consumed += 1;
            Ok(true)
        }

        fn statistics(&self) -> Statistics {
            Statistics {
                mean_x: self.state.consumed as f64,
                mean_y: 0.0,
                variance_x: 0.0,
                variance_y: 0.0,
                correlation: 0.0,
            }
        }

        fn get_state(&self) -> Self::State {
            OpaqueState {
                consumed: self.state.consumed,
            }
        }

        fn set_state(&mut self, state: Self::State) {
            self.state = state;
        }
    }

    #[test]
    fn an_opaque_state_engine_drives_through_the_same_trait() {
        let mut engine = OpaqueEngine::new(3);
        drain(&mut engine).expect("drain succeeds");
        assert_eq!(engine.statistics().mean_x, 3.0);

        let mut replacement = OpaqueEngine::new(3);
        swap(&engine, &mut replacement);
        drain(&mut replacement).expect("drain succeeds");
        assert_eq!(replacement.statistics().mean_x, 3.0);
    }
}

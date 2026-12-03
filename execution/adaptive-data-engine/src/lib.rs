//! The Stage 0 reference data engine.
//!
//! The PoC analyses a CSV file without an external engine
//! (`docs/13-poc.md`), and this crate is that self-built engine. It is
//! deliberately small and dependency-free:
//!
//! - a CSV parser ([`Table`]) that supports quoting, commas and embedded
//!   newlines;
//! - online accumulators ([`Moments`], [`Covariance`]) for mean, variance and
//!   correlation;
//! - a resumable [`EngineState`] that holds the processing position and the
//!   accumulated statistics, and an [`Engine`] that drives them.
//!
//! The engine is the seam an external engine (Polars, Arrow) replaces later:
//! the Workspace runtime only needs the incremental `step` and the plain-data
//! state snapshot, not the engine's internals (`docs/13-poc.md`). Stage 0 keeps
//! the engine in-process and trusted; it is not a sandbox.

mod csv;
mod engine;
mod state;
mod stats;

pub use csv::{CsvError, Table};
pub use engine::{Engine, EngineError, Statistics};
pub use state::EngineState;
pub use stats::{Covariance, Moments};

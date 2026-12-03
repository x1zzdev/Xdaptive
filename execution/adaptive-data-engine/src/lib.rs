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
//!   accumulated statistics, and an [`Engine`] that drives them;
//! - the [`DataEngine`] interface and its opaque state boundary;
//! - the two-layer consistency rule of
//!   [RFC 0002](../../docs/rfc/0002-stage0-execution-contract.md) —
//!   [`statistics_equivalent`] and [`state_preserved`] over [`Tolerance::POC`].
//!
//! The runtime drives an engine only through [`DataEngine`], so an external
//! engine (Polars, Arrow) can replace the reference engine later without the
//! runtime learning its internals (`docs/13-poc.md`). The engine's state is
//! opaque to the runtime: the runtime snapshots and restores it but never reads
//! its fields (`docs/07-execution-model.md`). Stage 0 keeps the engine
//! in-process and trusted; it is not a sandbox.

mod csv;
mod engine;
mod interface;
mod state;
mod stats;
mod verification;

pub use csv::{CsvError, Table};
pub use engine::{Engine, EngineError, Statistics};
pub use interface::DataEngine;
pub use state::EngineState;
pub use stats::{Covariance, Moments};
pub use verification::{Tolerance, state_preserved, statistics_equivalent};

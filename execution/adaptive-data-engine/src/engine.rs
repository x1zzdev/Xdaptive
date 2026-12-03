//! The reference data engine: a resumable CSV correlation pass.
//!
//! The engine ties the three parts together. It owns a parsed [`Table`] and two
//! column indices, consumes the rows one at a time through [`Engine::step`], and
//! keeps its progress in an [`EngineState`]. Because the pass is incremental and
//! its state is plain data, the Workspace runtime can snapshot it, migrate it to
//! a replacement Capability, and resume (`docs/13-poc.md`).

use core::fmt;

use crate::csv::Table;
use crate::state::EngineState;

/// The statistics the PoC reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Statistics {
    /// The mean of the first column.
    pub mean_x: f64,
    /// The mean of the second column.
    pub mean_y: f64,
    /// The population variance of the first column.
    pub variance_x: f64,
    /// The population variance of the second column.
    pub variance_y: f64,
    /// Pearson's correlation between the two columns.
    pub correlation: f64,
}

/// A reason the engine could not process a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineError {
    /// A requested column name is not a header of the table.
    UnknownColumn(String),
    /// A row is shorter than the requested column.
    MissingField {
        /// The zero-based index of the row.
        row: usize,
        /// The zero-based index of the column.
        column: usize,
    },
    /// A cell could not be read as a number.
    NotNumeric {
        /// The zero-based index of the row.
        row: usize,
        /// The zero-based index of the column.
        column: usize,
        /// The offending cell, trimmed.
        value: String,
    },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownColumn(name) => write!(f, "unknown column '{name}'"),
            Self::MissingField { row, column } => {
                write!(f, "row {row} has no column {column}")
            }
            Self::NotNumeric { row, column, value } => {
                write!(f, "row {row} column {column} is not numeric: '{value}'")
            }
        }
    }
}

impl std::error::Error for EngineError {}

/// A resumable two-column statistics pass over a [`Table`].
#[derive(Clone, Debug, PartialEq)]
pub struct Engine {
    table: Table,
    x_column: usize,
    y_column: usize,
    state: EngineState,
}

impl Engine {
    /// Creates an engine over `table` for the columns named `x` and `y`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::UnknownColumn`] when a name is not a header.
    pub fn new(table: Table, x: &str, y: &str) -> Result<Self, EngineError> {
        let x_column = table
            .column_index(x)
            .ok_or_else(|| EngineError::UnknownColumn(x.to_string()))?;
        let y_column = table
            .column_index(y)
            .ok_or_else(|| EngineError::UnknownColumn(y.to_string()))?;
        Ok(Self {
            table,
            x_column,
            y_column,
            state: EngineState::new(),
        })
    }

    /// The current processing state.
    #[must_use]
    pub const fn state(&self) -> &EngineState {
        &self.state
    }

    /// Replaces the processing state, for example with a migrated snapshot.
    ///
    /// Processing then resumes at the restored position, so the engine never
    /// re-reads a consumed row.
    pub fn set_state(&mut self, state: EngineState) {
        self.state = state;
    }

    /// Consumes the next row and updates the state.
    ///
    /// Returns `true` when a row was consumed, and `false` once the end of the
    /// table is reached. A row that cannot be read leaves the state unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when the row is too short or a cell is not a
    /// number.
    pub fn step(&mut self) -> Result<bool, EngineError> {
        let row_index = self.state.position;
        let Some(row) = self.table.rows().get(row_index) else {
            return Ok(false);
        };
        let x = numeric(row, self.x_column, row_index)?;
        let y = numeric(row, self.y_column, row_index)?;
        self.state.record(x, y);
        Ok(true)
    }

    /// Consumes every remaining row.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from [`Engine::step`].
    pub fn run(&mut self) -> Result<(), EngineError> {
        while self.step()? {}
        Ok(())
    }

    /// The statistics accumulated so far.
    #[must_use]
    pub fn statistics(&self) -> Statistics {
        let statistics = &self.state.statistics;
        Statistics {
            mean_x: statistics.mean_x(),
            mean_y: statistics.mean_y(),
            variance_x: statistics.variance_x(),
            variance_y: statistics.variance_y(),
            correlation: statistics.correlation(),
        }
    }
}

/// Reads `row[column]` as a number, trimming surrounding whitespace.
fn numeric(row: &[String], column: usize, row_index: usize) -> Result<f64, EngineError> {
    let cell = row.get(column).ok_or(EngineError::MissingField {
        row: row_index,
        column,
    })?;
    let trimmed = cell.trim();
    trimmed.parse::<f64>().map_err(|_| EngineError::NotNumeric {
        row: row_index,
        column,
        value: trimmed.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Engine, EngineError, Statistics};
    use crate::csv::Table;
    use crate::state::EngineState;

    /// Absolute tolerance for the statistics tests.
    const EPS: f64 = 1e-12;

    fn engine() -> Engine {
        let table = Table::parse("x,y\n1,2\n2,4\n3,6\n").expect("table parses");
        Engine::new(table, "x", "y").expect("columns exist")
    }

    fn assert_close(actual: &Statistics, expected: &Statistics) {
        assert!((actual.mean_x - expected.mean_x).abs() < EPS);
        assert!((actual.mean_y - expected.mean_y).abs() < EPS);
        assert!((actual.variance_x - expected.variance_x).abs() < EPS);
        assert!((actual.variance_y - expected.variance_y).abs() < EPS);
        assert!((actual.correlation - expected.correlation).abs() < EPS);
    }

    #[test]
    fn runs_the_whole_table() {
        let mut engine = engine();
        engine.run().expect("run succeeds");

        let expected = Statistics {
            mean_x: 2.0,
            mean_y: 4.0,
            variance_x: 2.0 / 3.0,
            variance_y: 8.0 / 3.0,
            correlation: 1.0,
        };
        assert_close(&engine.statistics(), &expected);
        assert_eq!(engine.state().position, 3);
    }

    #[test]
    fn step_advances_one_row_and_stops_at_the_end() {
        let mut engine = engine();
        assert!(engine.step().expect("step succeeds"));
        assert_eq!(engine.state().position, 1);
        assert!(engine.step().expect("step succeeds"));
        assert!(engine.step().expect("step succeeds"));
        assert!(!engine.step().expect("step succeeds"));
        assert_eq!(engine.state().position, 3);
    }

    #[test]
    fn a_snapshot_migrates_and_resumes_without_rereading() {
        let mut original = engine();
        original.step().expect("step succeeds");
        let snapshot = *original.state();

        let mut replacement = engine();
        replacement.set_state(snapshot);
        replacement.run().expect("run succeeds");

        let mut expected = engine();
        expected.run().expect("run succeeds");
        assert_close(&replacement.statistics(), &expected.statistics());
        assert_eq!(replacement.state(), expected.state());
    }

    #[test]
    fn an_unknown_column_is_rejected() {
        let table = Table::parse("x,y\n1,2\n").expect("table parses");
        assert_eq!(
            Engine::new(table, "x", "z"),
            Err(EngineError::UnknownColumn("z".to_string()))
        );
    }

    #[test]
    fn a_non_numeric_cell_is_rejected_without_advancing() {
        let table = Table::parse("x,y\n1,2\noops,4\n").expect("table parses");
        let mut engine = Engine::new(table, "x", "y").expect("columns exist");
        engine.step().expect("first row is numeric");

        assert_eq!(
            engine.step(),
            Err(EngineError::NotNumeric {
                row: 1,
                column: 0,
                value: "oops".to_string(),
            })
        );
        assert_eq!(engine.state().position, 1);
    }

    #[test]
    fn a_missing_field_is_rejected() {
        let table = Table::parse("x,y\n1\n").expect("table parses");
        let mut engine = Engine::new(table, "x", "y").expect("columns exist");
        assert_eq!(
            engine.step(),
            Err(EngineError::MissingField { row: 0, column: 1 })
        );
    }

    #[test]
    fn a_restored_state_resumes_at_the_right_row() {
        let mut engine = engine();
        let mut state = EngineState::new();
        state.record(1.0, 2.0);
        state.record(2.0, 4.0);
        engine.set_state(state);

        assert!(engine.step().expect("step succeeds"));
        assert_eq!(engine.state().position, 3);
        assert!(!engine.step().expect("step succeeds"));
    }
}

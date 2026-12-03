//! The Stage 0 CSV parser.
//!
//! The PoC analyses a CSV file, so the parser must be trustworthy enough that
//! the experiment's result is meaningful (`docs/13-poc.md`). It supports the
//! basic CSV rules: a header record, comma-separated fields, double-quote
//! quoting with `""` as an escaped quote, and commas and embedded newlines
//! inside a quoted field. It rejects a malformed record rather than guessing.

use core::fmt;

/// A reason a CSV document could not be parsed.
///
/// The parser is strict on purpose: a quoted field that is never closed, a
/// quote inside an unquoted field, or characters after a closing quote are
/// rejected. Guessing would make the PoC's result untrustworthy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvError {
    /// A quoted field reached the end of the input without a closing quote.
    UnclosedQuote,
    /// A double quote appeared inside an unquoted field.
    UnexpectedQuote,
    /// A non-delimiter character followed a closing double quote.
    UnexpectedCharacterAfterQuote,
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::UnclosedQuote => "quoted field is never closed",
            Self::UnexpectedQuote => "double quote inside an unquoted field",
            Self::UnexpectedCharacterAfterQuote => "character after a closing double quote",
        };
        f.write_str(message)
    }
}

impl std::error::Error for CsvError {}

/// A parsed CSV document: one header record and the data records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    /// Parses `input` into a [`Table`].
    ///
    /// The first record is the header. A blank line is skipped, and a single
    /// trailing newline does not produce an empty record.
    ///
    /// # Errors
    ///
    /// Returns [`CsvError`] when the input violates the quoting rules.
    pub fn parse(input: &str) -> Result<Self, CsvError> {
        let mut records = Vec::new();
        let mut record: Vec<String> = Vec::new();
        let mut field = String::new();
        let mut state = State::FieldStart;

        let mut chars = input.chars().peekable();
        while let Some(c) = chars.next() {
            state = match state {
                State::FieldStart => match c {
                    '"' => State::Quoted,
                    ',' => {
                        record.push(core::mem::take(&mut field));
                        State::FieldStart
                    }
                    '\n' => end_record(&mut records, &mut record, &mut field, false),
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        end_record(&mut records, &mut record, &mut field, false)
                    }
                    other => {
                        field.push(other);
                        State::Unquoted
                    }
                },
                State::Unquoted => match c {
                    ',' => {
                        record.push(core::mem::take(&mut field));
                        State::FieldStart
                    }
                    '\n' => end_record(&mut records, &mut record, &mut field, false),
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        end_record(&mut records, &mut record, &mut field, false)
                    }
                    '"' => return Err(CsvError::UnexpectedQuote),
                    other => {
                        field.push(other);
                        State::Unquoted
                    }
                },
                State::Quoted => match c {
                    '"' => State::AfterQuote,
                    other => {
                        field.push(other);
                        State::Quoted
                    }
                },
                State::AfterQuote => match c {
                    '"' => {
                        field.push('"');
                        State::Quoted
                    }
                    ',' => {
                        record.push(core::mem::take(&mut field));
                        State::FieldStart
                    }
                    '\n' => end_record(&mut records, &mut record, &mut field, true),
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        end_record(&mut records, &mut record, &mut field, true)
                    }
                    _ => return Err(CsvError::UnexpectedCharacterAfterQuote),
                },
            };
        }

        match state {
            State::Quoted => return Err(CsvError::UnclosedQuote),
            State::FieldStart => {
                // `record` is non-empty only after a trailing delimiter such as
                // `a,`, whose final empty field has not been pushed yet.
                if !record.is_empty() {
                    record.push(field);
                    records.push(record);
                }
            }
            State::Unquoted | State::AfterQuote => {
                record.push(field);
                records.push(record);
            }
        }

        let mut records = records.into_iter();
        let headers = records.next().unwrap_or_default();
        Ok(Self {
            headers,
            rows: records.collect(),
        })
    }

    /// The header names, in column order.
    #[must_use]
    pub fn headers(&self) -> &[String] {
        &self.headers
    }

    /// The data records, each a list of fields in column order.
    #[must_use]
    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }

    /// The column index for `name`, or `None` when there is no such header.
    #[must_use]
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|header| header == name)
    }
}

/// Appends the current record to `records`, unless it is a blank line.
///
/// `has_field` is true when the record already holds a committed field, which
/// distinguishes a blank line from a record whose last field is quoted-empty.
fn end_record(
    records: &mut Vec<Vec<String>>,
    record: &mut Vec<String>,
    field: &mut String,
    has_field: bool,
) -> State {
    if record.is_empty() && field.is_empty() && !has_field {
        return State::FieldStart;
    }
    record.push(core::mem::take(field));
    records.push(core::mem::take(record));
    State::FieldStart
}

/// The parser state while scanning a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// At the beginning of a field, before any character.
    FieldStart,
    /// Inside an unquoted field.
    Unquoted,
    /// Inside a quoted field.
    Quoted,
    /// Just after the closing quote of a quoted field.
    AfterQuote,
}

#[cfg(test)]
mod tests {
    use super::{CsvError, Table};

    fn table(input: &str) -> Table {
        Table::parse(input).expect("input parses")
    }

    #[test]
    fn parses_headers_and_rows() {
        let parsed = table("x,y\n1,2\n3,4\n");
        assert_eq!(parsed.headers(), ["x", "y"]);
        assert_eq!(
            parsed.rows(),
            [
                vec!["1".to_string(), "2".to_string()],
                vec!["3".to_string(), "4".to_string()],
            ]
        );
    }

    #[test]
    fn supports_crlf_line_endings() {
        let parsed = table("x,y\r\n1,2\r\n");
        assert_eq!(parsed.headers(), ["x", "y"]);
        assert_eq!(parsed.rows(), [vec!["1".to_string(), "2".to_string()]]);
    }

    #[test]
    fn keeps_commas_and_newlines_inside_quotes() {
        let parsed = table("name,note\n\"a,b\",\"line1\nline2\"\n");
        assert_eq!(parsed.rows()[0][0], "a,b");
        assert_eq!(parsed.rows()[0][1], "line1\nline2");
    }

    #[test]
    fn unescapes_a_doubled_quote() {
        let parsed = table("a\n\"say \"\"hi\"\"\"\n");
        assert_eq!(parsed.rows()[0][0], "say \"hi\"");
    }

    #[test]
    fn parses_an_empty_quoted_field() {
        let parsed = table("a,b\n\"\",1\n");
        assert_eq!(parsed.rows()[0][0], "");
        assert_eq!(parsed.rows()[0][1], "1");
    }

    #[test]
    fn skips_blank_lines_and_a_trailing_newline() {
        let parsed = table("x,y\n\n1,2\n");
        assert_eq!(parsed.rows(), [vec!["1".to_string(), "2".to_string()]]);
    }

    #[test]
    fn pushes_a_trailing_empty_field() {
        let parsed = table("x,y\n1,\n");
        assert_eq!(parsed.rows()[0], ["1".to_string(), String::new()]);
    }

    #[test]
    fn rejects_an_unclosed_quote() {
        assert_eq!(Table::parse("a\n\"oops\n"), Err(CsvError::UnclosedQuote));
    }

    #[test]
    fn rejects_a_quote_inside_an_unquoted_field() {
        assert_eq!(Table::parse("a\nb\"c\n"), Err(CsvError::UnexpectedQuote));
    }

    #[test]
    fn rejects_characters_after_a_closing_quote() {
        assert_eq!(
            Table::parse("a\n\"b\"c\n"),
            Err(CsvError::UnexpectedCharacterAfterQuote)
        );
    }

    #[test]
    fn empty_input_has_no_headers_or_rows() {
        let parsed = table("");
        assert!(parsed.headers().is_empty());
        assert!(parsed.rows().is_empty());
    }

    #[test]
    fn finds_a_column_index_by_name() {
        let parsed = table("x,y,z\n");
        assert_eq!(parsed.column_index("y"), Some(1));
        assert_eq!(parsed.column_index("missing"), None);
    }
}

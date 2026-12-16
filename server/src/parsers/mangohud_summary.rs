//! Stub for MangoHud `_summary.csv`.
//!
//! The project brief asked for a real parser only once a sample was available,
//! and explicitly said not to guess the schema. No MangoHud summary file has
//! been supplied, so this parser is intentionally behind the same interface and
//! always returns a clear "not implemented" error. The parser registry routes
//! files named `*_summary.csv` here only after the content has failed to match
//! the per-frame header.

use super::{LogParser, ParseFailure, ParseIssue, ParsedLog, ParserId};

pub const PARSER_VERSION: &str = "mangohud-summary-stub-v1";

pub const NOT_IMPLEMENTED_MESSAGE: &str = "MangoHud _summary.csv parser is not implemented: no summary sample was provided, so its format was not guessed";

#[derive(Debug, Clone, Copy, Default)]
pub struct MangohudSummaryParser;

impl LogParser for MangohudSummaryParser {
    fn id(&self) -> ParserId {
        ParserId::MangohudSummary
    }

    fn version(&self) -> &'static str {
        PARSER_VERSION
    }

    fn parse(&self, _input: &[u8]) -> Result<ParsedLog, ParseFailure> {
        Err(not_implemented_failure())
    }
}

pub fn not_implemented_failure() -> ParseFailure {
    ParseFailure::single(
        Some(ParserId::MangohudSummary),
        ParseIssue::new("not_implemented", NOT_IMPLEMENTED_MESSAGE),
    )
}

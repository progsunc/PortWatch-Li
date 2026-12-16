//! Pluggable log parsers.
//!
//! Phase 1 implements two parsers from real samples:
//! * `mangohud_frames`: MangoHud per-frame CSV logs.
//! * `buildwatch`: BuildWatch benchmark JSON.
//!
//! `mangohud_summary` is a stub behind the same interface. No summary sample
//! was provided, so its format is deliberately not guessed.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::series::FrameLog;

pub mod buildwatch;
pub mod mangohud;
pub mod mangohud_summary;

pub use buildwatch::{AggregateBenchmark, BuildwatchParser};
pub use mangohud::MangohudFramesParser;
pub use mangohud_summary::MangohudSummaryParser;

/// No parser returns more than this many issues; a final synthetic issue says
/// how many were omitted. This keeps an extremely malformed upload bounded.
pub const MAX_ISSUES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParserId {
    MangohudFrames,
    MangohudSummary,
    Buildwatch,
}

impl ParserId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MangohudFrames => "mangohud_frames",
            Self::MangohudSummary => "mangohud_summary",
            Self::Buildwatch => "buildwatch",
        }
    }
}

impl fmt::Display for ParserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One reason a file could not be imported. CSV issues carry a 1-based
/// physical line; JSON issues may carry a line and column; schema issues carry
/// a JSON pointer or CSV column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseIssue {
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub field: Option<String>,
    pub code: String,
    pub message: String,
}

impl ParseIssue {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            line: None,
            column: None,
            field: None,
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn at_line(mut self, line: u32) -> Self {
        self.line = Some(line);
        self
    }

    pub fn at_column(mut self, column: u32) -> Self {
        self.column = Some(column);
        self
    }

    pub fn with_optional_column(mut self, column: Option<u32>) -> Self {
        self.column = column;
        self
    }

    pub fn at_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }
}

impl fmt::Display for ParseIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.code)?;
        if let Some(line) = self.line {
            write!(f, " line {line}")?;
        }
        if let Some(column) = self.column {
            write!(f, ", column {column}")?;
        }
        if let Some(field) = &self.field {
            write!(f, " ({field})")?;
        }
        write!(f, ": {}", self.message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseFailure {
    pub parser: Option<ParserId>,
    pub issues: Vec<ParseIssue>,
}

impl ParseFailure {
    pub fn new(parser: Option<ParserId>, issues: Vec<ParseIssue>) -> Self {
        Self { parser, issues }
    }

    pub fn single(parser: Option<ParserId>, issue: ParseIssue) -> Self {
        Self {
            parser,
            issues: vec![issue],
        }
    }

    pub fn issues_for_line(&self, line: u32) -> Vec<&ParseIssue> {
        self.issues
            .iter()
            .filter(|issue| issue.line == Some(line))
            .collect()
    }
}

impl fmt::Display for ParseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(parser) = self.parser {
            write!(f, "{parser}: ")?;
        }
        write!(f, "file rejected")?;
        for issue in &self.issues {
            write!(f, "\n  {issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseFailure {}

/// Collects parse issues up to [`MAX_ISSUES`].
#[derive(Debug, Default)]
pub(crate) struct IssueCollector {
    issues: Vec<ParseIssue>,
    omitted: usize,
}

impl IssueCollector {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn push(&mut self, issue: ParseIssue) {
        if self.issues.len() < MAX_ISSUES {
            self.issues.push(issue);
        } else {
            self.omitted += 1;
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.issues.is_empty() && self.omitted == 0
    }

    pub(crate) fn finish(mut self) -> Vec<ParseIssue> {
        if self.omitted > 0 {
            self.issues.push(ParseIssue::new(
                "too_many_errors",
                format!(
                    "{} additional error(s) omitted after the first {MAX_ISSUES}",
                    self.omitted
                ),
            ));
        }
        self.issues
    }
}

pub(crate) fn failure(parser: ParserId, collector: IssueCollector) -> ParseFailure {
    ParseFailure::new(Some(parser), collector.finish())
}

pub trait LogParser {
    fn id(&self) -> ParserId;
    fn version(&self) -> &'static str;
    fn parse(&self, input: &[u8]) -> Result<ParsedLog, ParseFailure>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogMetadata {
    /// Key/value fields reported by the log, e.g. the MangoHud metadata table
    /// or BuildWatch's structured hardware/settings fields. Empty values are
    /// retained as empty strings.
    pub fields: BTreeMap<String, String>,
    /// Non-fatal notices extracted while parsing (for example a BuildWatch
    /// benchmark that marks itself invalid, or a resolution string that could
    /// not be split into width and height). Warnings never turn reported
    /// values into measured ones.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum ParsedData {
    /// A per-frame series from a MangoHud log.
    Frames(FrameLog),
    /// Aggregate values reported by BuildWatch. There is no per-frame series.
    Aggregate(AggregateBenchmark),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedLog {
    pub parser: ParserId,
    pub parser_version: String,
    pub metadata: LogMetadata,
    pub data: ParsedData,
}

impl ParsedLog {
    pub fn frames(&self) -> Option<&FrameLog> {
        match &self.data {
            ParsedData::Frames(frames) => Some(frames),
            ParsedData::Aggregate(_) => None,
        }
    }

    pub fn aggregate(&self) -> Option<&AggregateBenchmark> {
        match &self.data {
            ParsedData::Frames(_) => None,
            ParsedData::Aggregate(aggregate) => Some(aggregate),
        }
    }

    /// Number of per-frame rows, or `None` for aggregate-only logs. BuildWatch's
    /// reported `totalFrames` is not a per-frame row count.
    pub fn per_frame_rows(&self) -> Option<u64> {
        self.frames().map(|frames| frames.row_count() as u64)
    }
}

/// Strip a leading UTF-8 byte-order mark, if present.
pub(crate) fn strip_utf8_bom(input: &[u8]) -> &[u8] {
    input.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(input)
}

fn is_json_object(input: &[u8]) -> bool {
    let input = strip_utf8_bom(input);
    matches!(
        input.iter().find(|byte| !byte.is_ascii_whitespace()),
        Some(b'{')
    )
}

fn has_summary_filename_hint(filename_hint: Option<&str>) -> bool {
    filename_hint
        .map(|name| name.to_ascii_lowercase().ends_with("_summary.csv"))
        .unwrap_or(false)
}

/// Detect the parser from content. A `_summary.csv` filename is used only to
/// route to the not-implemented summary stub after the content failed to match
/// a per-frame header; the summary format itself is not guessed.
pub fn detect_parser(input: &[u8], filename_hint: Option<&str>) -> Result<ParserId, ParseFailure> {
    if is_json_object(input) {
        return Ok(ParserId::Buildwatch);
    }
    if mangohud::looks_like_mangohud_frames(input) {
        return Ok(ParserId::MangohudFrames);
    }
    if has_summary_filename_hint(filename_hint) {
        return Ok(ParserId::MangohudSummary);
    }

    Err(ParseFailure::single(
        None,
        ParseIssue::new(
            "unknown_format",
            "unrecognized log format: expected a MangoHud per-frame CSV with a header containing 'fps' and 'frametime', or a BuildWatch benchmark JSON object",
        ),
    ))
}

/// Detect and parse a log. Parsing is all-or-nothing: any error returns
/// `Err(ParseFailure)` and no partially parsed data.
pub fn parse_log(input: &[u8], filename_hint: Option<&str>) -> Result<ParsedLog, ParseFailure> {
    match detect_parser(input, filename_hint)? {
        ParserId::MangohudFrames => MangohudFramesParser.parse(input),
        ParserId::MangohudSummary => MangohudSummaryParser.parse(input),
        ParserId::Buildwatch => BuildwatchParser.parse(input),
    }
}

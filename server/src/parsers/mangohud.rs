//! MangoHud per-frame CSV parser.
//!
//! Observed format (both supplied frame logs):
//!
//! ```text
//! metadata_header_1,...,metadata_header_n
//! metadata_value_1,...,metadata_value_n
//! fps,frametime,...
//! frame_1_1,frame_1_2,...
//! ```
//!
//! Detection is performed on the frame header (a record containing `fps` or
//! `frametime`), not on the filename. Zero or one metadata header/value pair is
//! accepted before the frame header. Every data row must have the same number
//! of fields as the header. Unknown optional columns are ignored for metrics
//! (the raw file is retained); empty optional cells are recorded as missing;
//! empty required cells and malformed numbers reject the file with a line
//! number.

use std::collections::{BTreeMap, BTreeSet};

use csv::ReaderBuilder;

use super::{
    IssueCollector, LogMetadata, LogParser, ParseFailure, ParseIssue, ParsedData, ParsedLog,
    ParserId, failure,
};
use crate::series::{ALL_COLUMNS, ColumnId, FrameLog};

pub const PARSER_VERSION: &str = "mangohud-frames-v1";

#[derive(Debug, Clone, Copy, Default)]
pub struct MangohudFramesParser;

#[derive(Debug, Clone)]
struct RawRecord {
    line: u32,
    fields: Vec<String>,
}

impl LogParser for MangohudFramesParser {
    fn id(&self) -> ParserId {
        ParserId::MangohudFrames
    }

    fn version(&self) -> &'static str {
        PARSER_VERSION
    }

    fn parse(&self, input: &[u8]) -> Result<ParsedLog, ParseFailure> {
        parse_mangohud_frames(input)
    }
}

fn normalize(text: &str, strip_bom: bool) -> String {
    let text = if strip_bom {
        text.strip_prefix('\u{feff}').unwrap_or(text)
    } else {
        text
    };
    text.trim().to_string()
}

fn is_frame_header_marker(fields: &[String]) -> bool {
    fields.iter().enumerate().any(|(index, field)| {
        let normalized = normalize(field, index == 0).to_ascii_lowercase();
        normalized == "fps" || normalized == "frametime"
    })
}

/// Content probe used by the parser registry. Scans the first records for a
/// frame-header marker. CSV read errors after a marker do not hide detection.
pub fn looks_like_mangohud_frames(input: &[u8]) -> bool {
    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(input);
    for record in reader.records().take(32) {
        match record {
            Ok(record) => {
                let fields: Vec<String> = record.iter().map(str::to_string).collect();
                if is_frame_header_marker(&fields) {
                    return true;
                }
            }
            Err(_) => return false,
        }
    }
    false
}

fn line_from_position(line: Option<u64>, fallback: usize) -> u32 {
    line.and_then(|line| u32::try_from(line).ok())
        .unwrap_or_else(|| u32::try_from(fallback + 1).unwrap_or(u32::MAX))
}

fn read_records(input: &[u8]) -> Result<Vec<RawRecord>, ParseFailure> {
    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(input);
    let mut records = Vec::new();

    for (index, record) in reader.records().enumerate() {
        match record {
            Ok(record) => {
                let line = line_from_position(record.position().map(csv::Position::line), index);
                let fields = record.iter().map(str::to_string).collect();
                records.push(RawRecord { line, fields });
            }
            Err(error) => {
                let line = error
                    .position()
                    .map(|position| line_from_position(Some(position.line()), index))
                    .unwrap_or_else(|| line_from_position(None, index));
                let column = error.position().and_then(|position| {
                    u32::try_from(position.byte()).ok().map(|_| {
                        // Byte offsets are not column numbers; report the record position only.
                        // The CSV crate does not expose a field index for UTF-8 errors.
                        0
                    })
                });
                let issue = ParseIssue::new("invalid_csv", error.to_string())
                    .at_line(line)
                    .with_optional_column(column.filter(|value| *value > 0));
                return Err(failure(ParserId::MangohudFrames, {
                    let mut collector = IssueCollector::new();
                    collector.push(issue);
                    collector
                }));
            }
        }
    }

    Ok(records)
}

fn parse_mangohud_frames(input: &[u8]) -> Result<ParsedLog, ParseFailure> {
    let mut issues = IssueCollector::new();

    if input.is_empty() {
        issues.push(ParseIssue::new("empty_file", "the uploaded file is empty").at_line(1));
        return Err(failure(ParserId::MangohudFrames, issues));
    }

    let records = read_records(input)?;
    if records.is_empty() {
        issues.push(ParseIssue::new("empty_file", "the uploaded file has no records").at_line(1));
        return Err(failure(ParserId::MangohudFrames, issues));
    }

    let header_index = records
        .iter()
        .position(|record| is_frame_header_marker(&record.fields));
    let Some(header_index) = header_index else {
        issues.push(
            ParseIssue::new(
                "missing_frame_header",
                "no frame-data header containing 'fps' or 'frametime' was found",
            )
            .at_line(records[0].line),
        );
        return Err(failure(ParserId::MangohudFrames, issues));
    };

    if header_index != 0 && header_index != 2 {
        issues.push(
            ParseIssue::new(
                "unexpected_preamble",
                format!(
                    "found the frame header after {header_index} preamble record(s); expected none or one metadata header/value pair (2 records)"
                ),
            )
            .at_line(records[header_index].line),
        );
        return Err(failure(ParserId::MangohudFrames, issues));
    }

    // Metadata header/value pair, when present.
    let mut metadata_fields = BTreeMap::new();
    if header_index == 2 {
        let key_record = &records[0];
        let value_record = &records[1];

        if key_record.fields.len() != value_record.fields.len() {
            issues.push(
                ParseIssue::new(
                    "metadata_field_count",
                    format!(
                        "metadata header has {} field(s) but the metadata value row has {}",
                        key_record.fields.len(),
                        value_record.fields.len()
                    ),
                )
                .at_line(value_record.line),
            );
            return Err(failure(ParserId::MangohudFrames, issues));
        }

        let mut seen_keys = BTreeSet::new();
        for (index, raw_key) in key_record.fields.iter().enumerate() {
            let key = normalize(raw_key, index == 0).to_ascii_lowercase();
            let column = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if key.is_empty() {
                issues.push(
                    ParseIssue::new("empty_metadata_key", "metadata column name is empty")
                        .at_line(key_record.line)
                        .at_column(column),
                );
                continue;
            }
            if !seen_keys.insert(key.clone()) {
                issues.push(
                    ParseIssue::new(
                        "duplicate_metadata_key",
                        format!("metadata column '{key}' appears more than once"),
                    )
                    .at_line(key_record.line)
                    .at_column(column)
                    .at_field(key),
                );
                continue;
            }
            let value = value_record.fields[index].trim().to_string();
            metadata_fields.insert(key, value);
        }
        if !issues.is_empty() {
            return Err(failure(ParserId::MangohudFrames, issues));
        }
    }

    // Frame header.
    let header_record = &records[header_index];
    let header_line = header_record.line;
    let mut header_names: Vec<String> = Vec::with_capacity(header_record.fields.len());
    let mut seen_headers = BTreeSet::new();
    for (index, raw_name) in header_record.fields.iter().enumerate() {
        let name = normalize(raw_name, index == 0).to_ascii_lowercase();
        let column = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if name.is_empty() {
            issues.push(
                ParseIssue::new("empty_column_name", "frame header column name is empty")
                    .at_line(header_line)
                    .at_column(column),
            );
            header_names.push(String::new());
            continue;
        }
        if !seen_headers.insert(name.clone()) {
            issues.push(
                ParseIssue::new(
                    "duplicate_column",
                    format!("column '{name}' appears more than once in the frame header"),
                )
                .at_line(header_line)
                .at_column(column)
                .at_field(name.clone()),
            );
        }
        header_names.push(name);
    }

    for required in ["fps", "frametime"] {
        if !header_names.iter().any(|name| name == required) {
            issues.push(
                ParseIssue::new(
                    "missing_required_column",
                    format!("MangoHud per-frame logs must contain a '{required}' column"),
                )
                .at_line(header_line)
                .at_field(required),
            );
        }
    }

    if !issues.is_empty() {
        return Err(failure(ParserId::MangohudFrames, issues));
    }

    let mut mapped: Vec<(usize, ColumnId)> = Vec::new();
    for (index, name) in header_names.iter().enumerate() {
        if let Some(column_id) = ColumnId::from_header(name) {
            mapped.push((index, column_id));
        }
    }
    for column in ALL_COLUMNS {
        if column.is_required() && !mapped.iter().any(|(_, id)| *id == column) {
            issues.push(
                ParseIssue::new(
                    "missing_required_column",
                    format!("required column '{}' is missing", column.header_name()),
                )
                .at_line(header_line)
                .at_field(column.header_name()),
            );
        }
    }
    if !issues.is_empty() {
        return Err(failure(ParserId::MangohudFrames, issues));
    }

    let mut columns: BTreeMap<ColumnId, Vec<Option<f64>>> = BTreeMap::new();
    for (_, column_id) in &mapped {
        columns
            .entry(*column_id)
            .or_insert_with(|| Vec::with_capacity(records.len().saturating_sub(header_index + 1)));
    }

    let mut rows_pushed = 0usize;
    let mut previous_elapsed: Option<f64> = None;

    for record in records.iter().skip(header_index + 1) {
        let line = record.line;

        if record.fields.len() != header_names.len() {
            issues.push(
                ParseIssue::new(
                    "wrong_field_count",
                    format!(
                        "expected {} field(s) from the frame header, found {}",
                        header_names.len(),
                        record.fields.len()
                    ),
                )
                .at_line(line),
            );
            continue;
        }

        let mut row_values: Vec<(ColumnId, Option<f64>)> = Vec::with_capacity(mapped.len());

        for (index, column_id) in &mapped {
            let field_name = header_names[*index].clone();
            let column_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let text = record.fields[*index].trim();

            if text.is_empty() {
                if column_id.is_required() {
                    issues.push(
                        ParseIssue::new(
                            "missing_required_value",
                            format!("required value for '{field_name}' is empty"),
                        )
                        .at_line(line)
                        .at_column(column_number)
                        .at_field(field_name),
                    );
                }
                row_values.push((*column_id, None));
                continue;
            }

            let value = match text.parse::<f64>() {
                Ok(value) if value.is_finite() => value,
                Ok(_) => {
                    issues.push(
                        ParseIssue::new(
                            "invalid_number",
                            format!("expected a finite number for '{field_name}', found '{text}'"),
                        )
                        .at_line(line)
                        .at_column(column_number)
                        .at_field(field_name),
                    );
                    row_values.push((*column_id, None));
                    continue;
                }
                Err(_) => {
                    issues.push(
                        ParseIssue::new(
                            "invalid_number",
                            format!("expected a number for '{field_name}', found '{text}'"),
                        )
                        .at_line(line)
                        .at_column(column_number)
                        .at_field(field_name),
                    );
                    row_values.push((*column_id, None));
                    continue;
                }
            };

            if column_id.is_required() {
                if value <= 0.0 {
                    issues.push(
                        ParseIssue::new(
                            "invalid_value",
                            format!("'{field_name}' must be greater than 0, found {value}"),
                        )
                        .at_line(line)
                        .at_column(column_number)
                        .at_field(field_name),
                    );
                    row_values.push((*column_id, None));
                } else {
                    row_values.push((*column_id, Some(value)));
                }
                continue;
            }

            if *column_id == ColumnId::ElapsedNs {
                if value < 0.0 {
                    issues.push(
                        ParseIssue::new(
                            "invalid_value",
                            format!("'elapsed' must not be negative, found {value}"),
                        )
                        .at_line(line)
                        .at_column(column_number)
                        .at_field(field_name),
                    );
                    row_values.push((*column_id, None));
                } else if let Some(previous) = previous_elapsed {
                    if value < previous {
                        issues.push(
                            ParseIssue::new(
                                "elapsed_not_monotonic",
                                format!(
                                    "'elapsed' must not decrease (previous frame {previous}, this frame {value})"
                                ),
                            )
                            .at_line(line)
                            .at_column(column_number)
                            .at_field(field_name),
                        );
                        row_values.push((*column_id, None));
                    } else {
                        previous_elapsed = Some(value);
                        row_values.push((*column_id, Some(value)));
                    }
                } else {
                    previous_elapsed = Some(value);
                    row_values.push((*column_id, Some(value)));
                }
                continue;
            }

            // Temperatures may legitimately be negative in extreme cooling;
            // every other optional column (loads, clocks, power, memory) is
            // non-negative.
            if !matches!(column_id, ColumnId::CpuTempC | ColumnId::GpuTempC) && value < 0.0 {
                issues.push(
                    ParseIssue::new(
                        "invalid_value",
                        format!("'{field_name}' must not be negative, found {value}"),
                    )
                    .at_line(line)
                    .at_column(column_number)
                    .at_field(field_name),
                );
                row_values.push((*column_id, None));
            } else {
                row_values.push((*column_id, Some(value)));
            }
        }

        for (column_id, value) in row_values {
            if let Some(values) = columns.get_mut(&column_id) {
                values.push(value);
            }
        }
        rows_pushed += 1;
    }

    if rows_pushed == 0 {
        issues.push(
            ParseIssue::new("no_frames", "the log contains a header but no frame rows")
                .at_line(header_line),
        );
    }

    if !issues.is_empty() {
        return Err(failure(ParserId::MangohudFrames, issues));
    }

    let frames = match FrameLog::new(rows_pushed, columns) {
        Ok(frames) => frames,
        Err(error) => {
            issues.push(ParseIssue::new("invalid_series", error.to_string()));
            return Err(failure(ParserId::MangohudFrames, issues));
        }
    };

    Ok(ParsedLog {
        parser: ParserId::MangohudFrames,
        parser_version: PARSER_VERSION.to_string(),
        metadata: LogMetadata {
            fields: metadata_fields,
            warnings: Vec::new(),
        },
        data: ParsedData::Frames(frames),
    })
}

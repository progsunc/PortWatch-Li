//! BuildWatch benchmark JSON parser.
//!
//! Implemented only against the supplied `buildwatch_benchmark.json` sample.
//! BuildWatch emits an aggregate report, not a per-frame log: this parser
//! extracts the reported performance bars, frametime percentiles, frame count,
//! VRAM/RAM peaks, validity markers and structured hardware/settings fields.
//! It does not scrape prose fields (`note`, footer or subtitle strings) and
//! does not read the screenshot path. Unknown fields are ignored.
//!
//! Required fields:
//! * `title`
//! * `specs.gpu`, `specs.resolution`
//! * `performance.targetFps`, `performance.bars` containing `Average`,
//!   `1% Low` and `0.1% Low`
//! * `frameTime.totalFrames`, `frameTime.medianMs`, `frameTime.p95Ms`,
//!   `frameTime.p99Ms`
//! * `meta` (optional typed fields inside it are validated when present)
//!
//! Other observed fields are optional and validated only when present.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    IssueCollector, LogMetadata, LogParser, ParseFailure, ParseIssue, ParsedData, ParsedLog,
    ParserId, failure, strip_utf8_bom,
};

pub const PARSER_VERSION: &str = "buildwatch-json-v1";

const REQUIRED_BARS: [&str; 3] = ["Average", "1% Low", "0.1% Low"];

#[derive(Debug, Clone, Copy, Default)]
pub struct BuildwatchParser;

/// Aggregate values reported by BuildWatch. These are never presented as
/// log-measured metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AggregateBenchmark {
    pub title: String,
    pub verdict: Option<String>,
    pub target_fps: f64,
    pub average_fps: f64,
    pub one_percent_low_fps: f64,
    pub point_one_percent_low_fps: f64,
    pub frametime_p50_ms: f64,
    pub frametime_p90_ms: Option<f64>,
    pub frametime_p95_ms: f64,
    pub frametime_p99_ms: f64,
    pub longest_ms: Option<f64>,
    pub over_50ms: Option<u64>,
    pub over_100ms: Option<u64>,
    /// Total frames reported by BuildWatch. This is not a per-frame row count.
    pub total_frames: u64,
    pub peak_vram_gib: Option<f64>,
    pub peak_ram_gib: Option<f64>,
    pub lowest_fps: Option<f64>,
    pub highest_fps: Option<f64>,
    pub reported_valid: Option<bool>,
    pub reported_warnings: Vec<String>,
    /// Any bars other than Average / 1% Low / 0.1% Low, e.g. `Min Equiv`.
    pub other_bars: BTreeMap<String, f64>,
}

impl LogParser for BuildwatchParser {
    fn id(&self) -> ParserId {
        ParserId::Buildwatch
    }

    fn version(&self) -> &'static str {
        PARSER_VERSION
    }

    fn parse(&self, input: &[u8]) -> Result<ParsedLog, ParseFailure> {
        parse_buildwatch(input)
    }
}

/// Extract the first `<digits> <x|×> <digits>` pair from a reported resolution
/// string such as `1920 × 1080 output`.
pub fn parse_resolution(text: &str) -> Option<(u32, u32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;

    while index < chars.len() && !chars[index].is_ascii_digit() {
        index += 1;
    }
    let width_start = index;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == width_start {
        return None;
    }
    let width: u32 = chars[width_start..index]
        .iter()
        .collect::<String>()
        .parse()
        .ok()?;

    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    match chars.get(index) {
        Some('x' | 'X' | '×') => index += 1,
        _ => return None,
    }
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    let height_start = index;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == height_start {
        return None;
    }
    let height: u32 = chars[height_start..index]
        .iter()
        .collect::<String>()
        .parse()
        .ok()?;

    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

#[derive(Debug, Clone, Copy)]
enum NumberRule {
    Positive,
    NonNegative,
}

impl NumberRule {
    fn allows(self, value: f64) -> bool {
        match self {
            Self::Positive => value > 0.0,
            Self::NonNegative => value >= 0.0,
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Positive => "greater than 0",
            Self::NonNegative => "non-negative",
        }
    }
}

fn field_issue(code: &str, message: impl Into<String>, pointer: impl Into<String>) -> ParseIssue {
    ParseIssue::new(code, message).at_field(pointer)
}

fn required_object<'a>(
    parent: &'a Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Option<&'a Map<String, Value>> {
    match parent.get(key) {
        None => {
            issues.push(field_issue(
                "missing_field",
                format!("missing required field {pointer}"),
                pointer,
            ));
            None
        }
        Some(value) => match value.as_object() {
            Some(object) => Some(object),
            None => {
                issues.push(field_issue(
                    "invalid_type",
                    format!("{pointer} must be an object"),
                    pointer,
                ));
                None
            }
        },
    }
}

fn optional_object<'a>(
    parent: &'a Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Option<&'a Map<String, Value>> {
    match parent.get(key) {
        None => None,
        Some(value) => match value.as_object() {
            Some(object) => Some(object),
            None => {
                issues.push(field_issue(
                    "invalid_type",
                    format!("{pointer} must be an object"),
                    pointer,
                ));
                None
            }
        },
    }
}

fn required_string(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Option<String> {
    match parent.get(key) {
        None => {
            issues.push(field_issue(
                "missing_field",
                format!("missing required field {pointer}"),
                pointer,
            ));
            None
        }
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value.trim().to_string()),
        Some(Value::String(_)) => {
            issues.push(field_issue(
                "empty_value",
                format!("{pointer} must not be empty"),
                pointer,
            ));
            None
        }
        Some(_) => {
            issues.push(field_issue(
                "invalid_type",
                format!("{pointer} must be a string"),
                pointer,
            ));
            None
        }
    }
}

fn optional_string(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Option<String> {
    match parent.get(key) {
        None => None,
        Some(Value::String(value)) => {
            let value = value.trim();
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        }
        Some(_) => {
            issues.push(field_issue(
                "invalid_type",
                format!("{pointer} must be a string"),
                pointer,
            ));
            None
        }
    }
}

fn required_number(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    rule: NumberRule,
    issues: &mut IssueCollector,
) -> Option<f64> {
    match parent.get(key) {
        None => {
            issues.push(field_issue(
                "missing_field",
                format!("missing required field {pointer}"),
                pointer,
            ));
            None
        }
        Some(value) => match value.as_f64() {
            Some(number) if number.is_finite() && rule.allows(number) => Some(number),
            Some(number) if number.is_finite() => {
                issues.push(field_issue(
                    "invalid_value",
                    format!("{pointer} must be {}, found {number}", rule.description()),
                    pointer,
                ));
                None
            }
            _ => {
                issues.push(field_issue(
                    "invalid_type",
                    format!("{pointer} must be a number"),
                    pointer,
                ));
                None
            }
        },
    }
}

fn optional_number(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    rule: NumberRule,
    issues: &mut IssueCollector,
) -> Option<f64> {
    match parent.get(key) {
        None => None,
        Some(value) => match value.as_f64() {
            Some(number) if number.is_finite() && rule.allows(number) => Some(number),
            Some(number) if number.is_finite() => {
                issues.push(field_issue(
                    "invalid_value",
                    format!("{pointer} must be {}, found {number}", rule.description()),
                    pointer,
                ));
                None
            }
            _ => {
                issues.push(field_issue(
                    "invalid_type",
                    format!("{pointer} must be a number"),
                    pointer,
                ));
                None
            }
        },
    }
}

fn required_u64(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    positive: bool,
    issues: &mut IssueCollector,
) -> Option<u64> {
    match parent.get(key) {
        None => {
            issues.push(field_issue(
                "missing_field",
                format!("missing required field {pointer}"),
                pointer,
            ));
            None
        }
        Some(value) => match value.as_u64() {
            Some(number) if !positive || number > 0 => Some(number),
            Some(number) => {
                issues.push(field_issue(
                    "invalid_value",
                    format!("{pointer} must be greater than 0, found {number}"),
                    pointer,
                ));
                None
            }
            None => {
                issues.push(field_issue(
                    "invalid_type",
                    format!("{pointer} must be a non-negative integer"),
                    pointer,
                ));
                None
            }
        },
    }
}

fn optional_u64(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Option<u64> {
    match parent.get(key) {
        None => None,
        Some(value) => match value.as_u64() {
            Some(number) => Some(number),
            None => {
                issues.push(field_issue(
                    "invalid_type",
                    format!("{pointer} must be a non-negative integer"),
                    pointer,
                ));
                None
            }
        },
    }
}

fn optional_bool(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Option<bool> {
    match parent.get(key) {
        None => None,
        Some(Value::Bool(value)) => Some(*value),
        Some(_) => {
            issues.push(field_issue(
                "invalid_type",
                format!("{pointer} must be a boolean"),
                pointer,
            ));
            None
        }
    }
}

fn optional_string_array(
    parent: &Map<String, Value>,
    key: &str,
    pointer: &str,
    issues: &mut IssueCollector,
) -> Vec<String> {
    let Some(value) = parent.get(key) else {
        return Vec::new();
    };
    let Some(array) = value.as_array() else {
        issues.push(field_issue(
            "invalid_type",
            format!("{pointer} must be an array of strings"),
            pointer,
        ));
        return Vec::new();
    };
    let mut strings = Vec::with_capacity(array.len());
    for (index, item) in array.iter().enumerate() {
        match item.as_str() {
            Some(text) => strings.push(text.to_string()),
            None => issues.push(field_issue(
                "invalid_type",
                format!("{pointer}/{index} must be a string"),
                format!("{pointer}/{index}"),
            )),
        }
    }
    strings
}

fn internal_failure(mut issues: IssueCollector, detail: &str) -> ParseFailure {
    issues.push(ParseIssue::new(
        "internal_validation_error",
        format!("BuildWatch parser could not assemble validated data: {detail}"),
    ));
    failure(ParserId::Buildwatch, issues)
}

macro_rules! validated {
    ($issues:ident, $value:expr, $name:literal) => {
        match $value {
            Some(value) => value,
            None => return Err(internal_failure($issues, $name)),
        }
    };
}

fn parse_buildwatch(input: &[u8]) -> Result<ParsedLog, ParseFailure> {
    let input = strip_utf8_bom(input);
    let mut issues = IssueCollector::new();

    let value: Value = match serde_json::from_slice(input) {
        Ok(value) => value,
        Err(error) => {
            let mut issue = ParseIssue::new("invalid_json", error.to_string());
            if let Ok(line) = u32::try_from(error.line())
                && line > 0
            {
                issue = issue.at_line(line);
            }
            if let Ok(column) = u32::try_from(error.column())
                && column > 0
            {
                issue = issue.at_column(column);
            }
            let mut collector = IssueCollector::new();
            collector.push(issue);
            return Err(failure(ParserId::Buildwatch, collector));
        }
    };

    let Some(root) = value.as_object() else {
        issues.push(field_issue(
            "invalid_type",
            "the BuildWatch document must be a JSON object",
            "/",
        ));
        return Err(failure(ParserId::Buildwatch, issues));
    };

    let title = required_string(root, "title", "/title", &mut issues);
    let verdict = optional_string(root, "verdict", "/verdict", &mut issues);

    // Only the fields needed to compute performance metrics are required; the
    // other observed sections are optional and validated only when present.
    let specs = optional_object(root, "specs", "/specs", &mut issues);
    let performance = required_object(root, "performance", "/performance", &mut issues);
    let frame_time = required_object(root, "frameTime", "/frameTime", &mut issues);
    let meta = optional_object(root, "meta", "/meta", &mut issues);

    let mut gpu = None;
    let mut resolution_text = None;
    let mut console_profile = None;
    let mut upscaling = None;
    let mut frame_gen = None;
    let mut ray_tracing = None;
    if let Some(specs) = specs {
        gpu = optional_string(specs, "gpu", "/specs/gpu", &mut issues);
        resolution_text = optional_string(specs, "resolution", "/specs/resolution", &mut issues);
        console_profile = optional_string(
            specs,
            "consoleProfile",
            "/specs/consoleProfile",
            &mut issues,
        );
        upscaling = optional_string(specs, "upscaling", "/specs/upscaling", &mut issues);
        frame_gen = optional_string(specs, "frameGen", "/specs/frameGen", &mut issues);
        ray_tracing = optional_string(specs, "rayTracing", "/specs/rayTracing", &mut issues);
    }

    let mut target_fps = None;
    let mut bars: BTreeMap<String, f64> = BTreeMap::new();
    if let Some(performance) = performance {
        target_fps = required_number(
            performance,
            "targetFps",
            "/performance/targetFps",
            NumberRule::Positive,
            &mut issues,
        );

        let bars_pointer = "/performance/bars";
        match performance.get("bars") {
            None => issues.push(field_issue(
                "missing_field",
                "missing required field /performance/bars",
                bars_pointer,
            )),
            Some(value) => match value.as_array() {
                None => issues.push(field_issue(
                    "invalid_type",
                    "/performance/bars must be an array",
                    bars_pointer,
                )),
                Some(array) => {
                    if array.is_empty() {
                        issues.push(field_issue(
                            "empty_value",
                            "/performance/bars must not be empty",
                            bars_pointer,
                        ));
                    }
                    for (index, item) in array.iter().enumerate() {
                        let item_pointer = format!("{bars_pointer}/{index}");
                        let Some(object) = item.as_object() else {
                            issues.push(field_issue(
                                "invalid_type",
                                format!("{item_pointer} must be an object"),
                                &item_pointer,
                            ));
                            continue;
                        };
                        let label_pointer = format!("{item_pointer}/label");
                        let value_pointer = format!("{item_pointer}/value");
                        let label = required_string(object, "label", &label_pointer, &mut issues);
                        let value = required_number(
                            object,
                            "value",
                            &value_pointer,
                            NumberRule::Positive,
                            &mut issues,
                        );
                        if let (Some(label), Some(value)) = (label, value)
                            && bars.insert(label.clone(), value).is_some()
                        {
                            issues.push(field_issue(
                                "duplicate_bar",
                                format!("performance bar '{label}' appears more than once"),
                                &label_pointer,
                            ));
                        }
                    }
                }
            },
        }

        for label in REQUIRED_BARS {
            if !bars.contains_key(label) {
                issues.push(field_issue(
                    "missing_bar",
                    format!("/performance/bars must contain a valid bar labelled '{label}'"),
                    bars_pointer,
                ));
            }
        }
    }

    let mut total_frames = None;
    let mut median_ms = None;
    let mut p95_ms = None;
    let mut p99_ms = None;
    let mut p90_ms = None;
    let mut longest_ms = None;
    let mut over_50_ms = None;
    let mut over_100_ms = None;
    if let Some(frame_time) = frame_time {
        total_frames = required_u64(
            frame_time,
            "totalFrames",
            "/frameTime/totalFrames",
            true,
            &mut issues,
        );
        median_ms = required_number(
            frame_time,
            "medianMs",
            "/frameTime/medianMs",
            NumberRule::Positive,
            &mut issues,
        );
        p95_ms = required_number(
            frame_time,
            "p95Ms",
            "/frameTime/p95Ms",
            NumberRule::Positive,
            &mut issues,
        );
        p99_ms = required_number(
            frame_time,
            "p99Ms",
            "/frameTime/p99Ms",
            NumberRule::Positive,
            &mut issues,
        );
        p90_ms = optional_number(
            frame_time,
            "p90Ms",
            "/frameTime/p90Ms",
            NumberRule::Positive,
            &mut issues,
        );
        longest_ms = optional_number(
            frame_time,
            "longestMs",
            "/frameTime/longestMs",
            NumberRule::Positive,
            &mut issues,
        );
        over_50_ms = optional_u64(frame_time, "over50Ms", "/frameTime/over50Ms", &mut issues);
        over_100_ms = optional_u64(frame_time, "over100Ms", "/frameTime/over100Ms", &mut issues);
    }

    let mut reported_valid = None;
    let mut reported_warnings = Vec::new();
    let mut meta_source = None;
    let mut meta_repo = None;
    let mut meta_version = None;
    let mut meta_cpu = None;
    let mut meta_ram = None;
    let mut meta_os = None;
    let mut meta_kernel = None;
    let mut meta_route = None;
    let mut peak_vram_gib = None;
    let mut peak_ram_gib = None;
    let mut lowest_fps = None;
    let mut highest_fps = None;
    if let Some(meta) = meta {
        reported_valid = optional_bool(meta, "valid", "/meta/valid", &mut issues);
        reported_warnings = optional_string_array(meta, "warnings", "/meta/warnings", &mut issues);
        meta_source = optional_string(meta, "source", "/meta/source", &mut issues);
        meta_repo = optional_string(meta, "repo", "/meta/repo", &mut issues);
        meta_version = optional_string(meta, "version", "/meta/version", &mut issues);
        meta_cpu = optional_string(meta, "cpu", "/meta/cpu", &mut issues);
        meta_ram = optional_string(meta, "ram", "/meta/ram", &mut issues);
        meta_os = optional_string(meta, "os", "/meta/os", &mut issues);
        meta_kernel = optional_string(meta, "kernel", "/meta/kernel", &mut issues);
        meta_route = optional_string(meta, "route", "/meta/route", &mut issues);
        peak_vram_gib = optional_number(
            meta,
            "peakVramGb",
            "/meta/peakVramGb",
            NumberRule::NonNegative,
            &mut issues,
        );
        peak_ram_gib = optional_number(
            meta,
            "peakRamGb",
            "/meta/peakRamGb",
            NumberRule::NonNegative,
            &mut issues,
        );
        lowest_fps = optional_number(
            meta,
            "lowestFps",
            "/meta/lowestFps",
            NumberRule::Positive,
            &mut issues,
        );
        highest_fps = optional_number(
            meta,
            "highestFps",
            "/meta/highestFps",
            NumberRule::Positive,
            &mut issues,
        );
    }

    if !issues.is_empty() {
        return Err(failure(ParserId::Buildwatch, issues));
    }

    let title = validated!(issues, title, "title");
    let target_fps = validated!(issues, target_fps, "performance.targetFps");
    let total_frames = validated!(issues, total_frames, "frameTime.totalFrames");
    let median_ms = validated!(issues, median_ms, "frameTime.medianMs");
    let p95_ms = validated!(issues, p95_ms, "frameTime.p95Ms");
    let p99_ms = validated!(issues, p99_ms, "frameTime.p99Ms");
    let average_fps = validated!(
        issues,
        bars.get("Average").copied(),
        "performance.bars[Average]"
    );
    let one_percent_low_fps = validated!(
        issues,
        bars.get("1% Low").copied(),
        "performance.bars[1% Low]"
    );
    let point_one_percent_low_fps = validated!(
        issues,
        bars.get("0.1% Low").copied(),
        "performance.bars[0.1% Low]"
    );

    let other_bars: BTreeMap<String, f64> = bars
        .into_iter()
        .filter(|(label, _)| !REQUIRED_BARS.contains(&label.as_str()))
        .collect();

    let mut fields = BTreeMap::new();
    let mut insert = |key: &str, value: Option<String>| {
        if let Some(value) = value {
            fields.insert(key.to_string(), value);
        }
    };
    insert("title", Some(title.clone()));
    insert("verdict", verdict.clone());
    insert("source", meta_source);
    insert("repo", meta_repo);
    insert("version", meta_version);
    insert("gpu", gpu);
    insert("cpu", meta_cpu);
    insert("ram", meta_ram);
    insert("os", meta_os);
    insert("kernel", meta_kernel);
    insert("console_profile", console_profile);
    insert("resolution", resolution_text.clone());
    insert("upscaler", upscaling);
    insert("frame_generation", frame_gen);
    insert("ray_tracing", ray_tracing);
    insert("scene", meta_route);
    insert(
        "target_fps",
        Some(if target_fps.fract() == 0.0 {
            format!("{target_fps:.0}")
        } else {
            target_fps.to_string()
        }),
    );

    let mut metadata_warnings = Vec::new();
    if let Some(resolution_text) = &resolution_text {
        match parse_resolution(resolution_text) {
            Some((width, height)) => {
                insert("resolution_width", Some(width.to_string()));
                insert("resolution_height", Some(height.to_string()));
            }
            None => metadata_warnings.push(format!(
                "specs.resolution '{resolution_text}' could not be parsed into width and height; fill resolution manually"
            )),
        }
    }
    if reported_valid == Some(false) {
        metadata_warnings.push("BuildWatch reports valid=false for this benchmark".to_string());
    }
    for warning in &reported_warnings {
        metadata_warnings.push(format!("BuildWatch reported warning: {warning}"));
    }

    let aggregate = AggregateBenchmark {
        title,
        verdict,
        target_fps,
        average_fps,
        one_percent_low_fps,
        point_one_percent_low_fps,
        frametime_p50_ms: median_ms,
        frametime_p90_ms: p90_ms,
        frametime_p95_ms: p95_ms,
        frametime_p99_ms: p99_ms,
        longest_ms,
        over_50ms: over_50_ms,
        over_100ms: over_100_ms,
        total_frames,
        peak_vram_gib,
        peak_ram_gib,
        lowest_fps,
        highest_fps,
        reported_valid,
        reported_warnings,
        other_bars,
    };

    Ok(ParsedLog {
        parser: ParserId::Buildwatch,
        parser_version: PARSER_VERSION.to_string(),
        metadata: LogMetadata {
            fields,
            warnings: metadata_warnings,
        },
        data: ParsedData::Aggregate(aggregate),
    })
}

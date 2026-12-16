mod common;

use common::{
    BUILDWATCH_SAMPLE, MANGOHUD_SAMPLE, VICTORY_FRAME_LOG, parse_buildwatch_sample,
    parse_mangohud_sample, parse_victory_frame_log,
};
use portwatch_server::parsers::buildwatch::BuildwatchParser;
use portwatch_server::parsers::mangohud::MangohudFramesParser;
use portwatch_server::parsers::mangohud_summary::{MangohudSummaryParser, NOT_IMPLEMENTED_MESSAGE};
use portwatch_server::parsers::{LogParser, MAX_ISSUES, ParseFailure, ParserId, parse_log};
use portwatch_server::series::ColumnId;

fn issue<'a>(
    failure: &'a ParseFailure,
    line: u32,
    code: &str,
) -> &'a portwatch_server::parsers::ParseIssue {
    failure
        .issues
        .iter()
        .find(|issue| issue.line == Some(line) && issue.code == code)
        .unwrap_or_else(|| {
            panic!(
                "no issue with line {line} and code {code} in {:#?}",
                failure.issues
            )
        })
}

#[test]
fn mangohud_sample_parses_as_per_frame_frames() {
    let parsed = parse_mangohud_sample();

    assert_eq!(parsed.parser, ParserId::MangohudFrames);
    assert_eq!(parsed.parser_version, "mangohud-frames-v1");
    assert_eq!(parsed.per_frame_rows(), Some(17_235));
    assert!(parsed.aggregate().is_none());
    assert!(parsed.metadata.warnings.is_empty());

    assert_eq!(parsed.metadata.fields.get("os").unwrap(), "Steam Runtime 4");
    assert_eq!(
        parsed.metadata.fields.get("cpu").unwrap(),
        "AMD Ryzen 7 5700X 8-Core Processor"
    );
    assert_eq!(
        parsed.metadata.fields.get("gpu").unwrap(),
        "AMD Radeon RX 6700 XT (RADV NAVI22)"
    );
    assert_eq!(parsed.metadata.fields.get("ram").unwrap(), "32778368");
    assert_eq!(
        parsed.metadata.fields.get("kernel").unwrap(),
        "7.3.7-2-cachyos"
    );
    assert_eq!(parsed.metadata.fields.get("driver").unwrap(), "");
    assert_eq!(
        parsed.metadata.fields.get("cpuscheduler").unwrap(),
        "performance"
    );

    let frames = parsed.frames().expect("per-frame data");
    assert_eq!(frames.row_count(), 17_235);
    assert_eq!(frames.column(ColumnId::Fps).unwrap()[0], Some(42.4304));
    assert_eq!(
        frames.column(ColumnId::FrametimeMs).unwrap()[0],
        Some(23.568)
    );
    assert_eq!(
        frames.column(ColumnId::ElapsedNs).unwrap()[0],
        Some(47_405_576.0)
    );
    assert_eq!(
        frames.column(ColumnId::ElapsedNs).unwrap()[17_234],
        Some(629_761_103_833.0)
    );
    assert_eq!(frames.present_count(ColumnId::Fps), 17_235);
    assert_eq!(frames.present_count(ColumnId::ProcessRssGib), 17_235);
}

#[test]
fn victory_file_is_registered_as_a_second_per_frame_log_not_a_summary() {
    let parsed = parse_victory_frame_log();

    assert_eq!(parsed.parser, ParserId::MangohudFrames);
    assert_eq!(parsed.per_frame_rows(), Some(24_822));
    assert!(parsed.aggregate().is_none());

    assert_eq!(parsed.metadata.fields.get("os").unwrap(), "CachyOS");
    assert_eq!(parsed.metadata.fields.get("ram").unwrap(), "32778376");
    assert_eq!(
        parsed.metadata.fields.get("gpu").unwrap(),
        "AMD Radeon RX 6700 XT (RADV NAVI22)"
    );

    let frames = parsed.frames().expect("per-frame data");
    assert_eq!(frames.row_count(), 24_822);
    assert_eq!(frames.column(ColumnId::Fps).unwrap()[0], Some(24.1198));
    assert_eq!(
        frames.column(ColumnId::FrametimeMs).unwrap()[0],
        Some(41.4598)
    );
    assert_eq!(
        frames.column(ColumnId::ElapsedNs).unwrap()[24_821],
        Some(1_185_348_605_800.0)
    );
}

#[test]
fn buildwatch_sample_parses_as_aggregate_only() {
    let parsed = parse_buildwatch_sample();

    assert_eq!(parsed.parser, ParserId::Buildwatch);
    assert_eq!(parsed.parser_version, "buildwatch-json-v1");
    assert_eq!(parsed.per_frame_rows(), None);
    assert!(parsed.frames().is_none());
    assert!(parsed.metadata.warnings.is_empty());

    let aggregate = parsed.aggregate().expect("aggregate data");
    assert_eq!(
        aggregate.title,
        "VIctory-xmem – GTA VI 10-Minute Benchmark (RT on)"
    );
    assert_eq!(
        aggregate.verdict.as_deref(),
        Some("Experimental – Playable (AMD)")
    );
    assert_eq!(aggregate.target_fps, 30.0);
    assert_eq!(aggregate.average_fps, 32.9);
    assert_eq!(aggregate.one_percent_low_fps, 19.1);
    assert_eq!(aggregate.point_one_percent_low_fps, 13.3);
    assert_eq!(aggregate.frametime_p50_ms, 29.7);
    assert_eq!(aggregate.frametime_p90_ms, Some(38.5));
    assert_eq!(aggregate.frametime_p95_ms, 42.4);
    assert_eq!(aggregate.frametime_p99_ms, 52.4);
    assert_eq!(aggregate.longest_ms, Some(164.1));
    assert_eq!(aggregate.over_50ms, Some(274));
    assert_eq!(aggregate.over_100ms, Some(3));
    assert_eq!(aggregate.total_frames, 18_744);
    assert_eq!(aggregate.peak_vram_gib, Some(11.1));
    assert_eq!(aggregate.peak_ram_gib, Some(4.5));
    assert_eq!(aggregate.lowest_fps, Some(21.2));
    assert_eq!(aggregate.highest_fps, Some(54.7));
    assert_eq!(aggregate.reported_valid, Some(true));
    assert!(aggregate.reported_warnings.is_empty());
    assert_eq!(aggregate.other_bars.get("Min Equiv"), Some(&6.1));

    let fields = &parsed.metadata.fields;
    assert_eq!(fields.get("os").unwrap(), "CachyOS");
    assert_eq!(fields.get("kernel").unwrap(), "7.3.7-2-cachyos");
    assert_eq!(
        fields.get("cpu").unwrap(),
        "AMD Ryzen 7 5700X 8-Core Processor"
    );
    assert_eq!(fields.get("ram").unwrap(), "31 GB");
    assert!(
        fields
            .get("gpu")
            .unwrap()
            .contains("Radeon RX 6700/6700 XT/6750 XT")
    );
    assert_eq!(fields.get("source").unwrap(), "VIctory-xmem");
    assert_eq!(fields.get("version").unwrap(), "267a2c3 (2026-12-13)");
    assert_eq!(fields.get("scene").unwrap(), "downtown");
    assert_eq!(fields.get("upscaler").unwrap(), "FSR 4 Quality");
    assert_eq!(fields.get("frame_generation").unwrap(), "Disabled");
    assert_eq!(fields.get("ray_tracing").unwrap(), "On");
    assert_eq!(fields.get("resolution").unwrap(), "1920 × 1080 output");
    assert_eq!(fields.get("resolution_width").unwrap(), "1920");
    assert_eq!(fields.get("resolution_height").unwrap(), "1080");
    assert_eq!(fields.get("target_fps").unwrap(), "30");
    // The local screenshot path is not extracted as application metadata.
    assert!(!fields.contains_key("screenshot"));
}

#[test]
fn buildwatch_does_not_depend_on_prose_or_vram_growth_fields() {
    let mut value: serde_json::Value = serde_json::from_slice(BUILDWATCH_SAMPLE).unwrap();
    let object = value.as_object_mut().unwrap();
    object.remove("note");
    object.remove("vramGrowth");
    object.remove("verdict");
    let performance = object
        .get_mut("performance")
        .unwrap()
        .as_object_mut()
        .unwrap();
    performance.remove("footerLeft");
    performance.remove("footerRight");
    let frame_time = object
        .get_mut("frameTime")
        .unwrap()
        .as_object_mut()
        .unwrap();
    frame_time.remove("subtitle");
    let meta = object.get_mut("meta").unwrap().as_object_mut().unwrap();
    meta.remove("screenshot");
    meta.remove("profile");
    meta.remove("routeStatus");

    let bytes = serde_json::to_vec(&value).unwrap();
    let parsed = parse_log(&bytes, Some("variant.json")).expect("variant should parse");
    let aggregate = parsed.aggregate().unwrap();
    assert_eq!(aggregate.target_fps, 30.0);
    assert_eq!(aggregate.average_fps, 32.9);
    assert_eq!(aggregate.total_frames, 18_744);
    assert_eq!(aggregate.verdict, None);
    assert!(aggregate.other_bars.contains_key("Min Equiv"));
}

#[test]
fn buildwatch_parses_with_only_the_required_fields() {
    let value = serde_json::json!({
        "title": "Minimal benchmark",
        "performance": {
            "targetFps": 60,
            "bars": [
                {"label": "Average", "value": 61.5},
                {"label": "1% Low", "value": 42.0},
                {"label": "0.1% Low", "value": 30.0}
            ]
        },
        "frameTime": {
            "totalFrames": 1234,
            "medianMs": 16.2,
            "p95Ms": 22.0,
            "p99Ms": 29.5
        }
    });
    let bytes = serde_json::to_vec(&value).unwrap();
    let parsed = parse_log(&bytes, Some("minimal.json")).expect("only required fields needed");
    assert_eq!(parsed.parser, ParserId::Buildwatch);
    assert!(parsed.metadata.warnings.is_empty());
    assert_eq!(
        parsed.metadata.fields.get("title").unwrap(),
        "Minimal benchmark"
    );
    assert_eq!(parsed.metadata.fields.get("gpu"), None);
    assert_eq!(parsed.metadata.fields.get("resolution"), None);
    let aggregate = parsed.aggregate().unwrap();
    assert_eq!(aggregate.average_fps, 61.5);
    assert_eq!(aggregate.total_frames, 1_234);
    assert_eq!(aggregate.verdict, None);
    assert_eq!(aggregate.reported_valid, None);
    assert!(aggregate.other_bars.is_empty());

    // Optional sections, when present, must still have the right shape.
    let mut wrong = value.clone();
    wrong["specs"] = serde_json::json!("not an object");
    wrong["meta"] = serde_json::json!([]);
    let failure = parse_log(
        &serde_json::to_vec(&wrong).unwrap(),
        Some("wrong_optional.json"),
    )
    .expect_err("wrong optional section types are schema errors");
    let fields: Vec<&str> = failure
        .issues
        .iter()
        .filter_map(|issue| issue.field.as_deref())
        .collect();
    assert!(fields.contains(&"/specs"), "{fields:?}");
    assert!(fields.contains(&"/meta"), "{fields:?}");
}

#[test]
fn mangohud_malformed_rows_are_rejected_with_line_errors() {
    let input = b"os,cpu\nTestOS,TestCPU\nfps,frametime,gpu_load\n60,16.6667,50\n61,16.39\n62,oops,55\n63,15.873,60\n";
    let failure = parse_log(input, Some("bad.csv")).expect_err("malformed rows must fail");

    assert_eq!(failure.parser, Some(ParserId::MangohudFrames));

    let wrong_count = issue(&failure, 5, "wrong_field_count");
    assert_eq!(wrong_count.field, None);
    assert!(wrong_count.message.contains("expected 3 field(s)"));

    let invalid_number = issue(&failure, 6, "invalid_number");
    assert_eq!(invalid_number.field.as_deref(), Some("frametime"));
    assert_eq!(invalid_number.column, Some(2));
    assert!(invalid_number.message.contains("'oops'"));

    // The valid rows are not returned in a partial result.
    assert_eq!(failure.issues_for_line(4).len(), 0);
    assert_eq!(failure.issues_for_line(7).len(), 0);
}

#[test]
fn mangohud_rejects_missing_required_values_and_negative_values() {
    let input = b"fps,frametime,gpu_load\n60,16.6667,50\n,16.3934,55\n60,0,-1\n";
    let failure = parse_log(input, Some("bad.csv")).expect_err("invalid values must fail");

    let missing = issue(&failure, 3, "missing_required_value");
    assert_eq!(missing.field.as_deref(), Some("fps"));
    assert_eq!(missing.column, Some(1));

    let non_positive = issue(&failure, 4, "invalid_value");
    assert_eq!(non_positive.field.as_deref(), Some("frametime"));
    assert_eq!(non_positive.column, Some(2));

    let negative = failure
        .issues
        .iter()
        .find(|issue| {
            issue.line == Some(4)
                && issue.code == "invalid_value"
                && issue.field.as_deref() == Some("gpu_load")
        })
        .expect("negative gpu_load issue");
    assert_eq!(negative.column, Some(3));
}

#[test]
fn mangohud_rejects_non_monotonic_elapsed_time() {
    let input = b"fps,frametime,elapsed\n60,16.6667,1000000000\n60,16.6667,2000000000\n60,16.6667,1500000000\n";
    let failure =
        parse_log(input, Some("bad_elapsed.csv")).expect_err("elapsed regression must fail");

    let regression = issue(&failure, 4, "elapsed_not_monotonic");
    assert_eq!(regression.field.as_deref(), Some("elapsed"));
    assert_eq!(regression.column, Some(3));
}

#[test]
fn mangohud_rejects_wrong_preamble_and_missing_columns() {
    let wrong_preamble = b"just,a,header\nfps,frametime\n60,16.67\n";
    let failure = parse_log(wrong_preamble, Some("bad.csv")).unwrap_err();
    assert_eq!(failure.parser, Some(ParserId::MangohudFrames));
    assert_eq!(issue(&failure, 2, "unexpected_preamble").line, Some(2));

    let missing_column = b"fps,gpu_load\n60,50\n";
    let failure = parse_log(missing_column, Some("bad.csv")).unwrap_err();
    let missing = issue(&failure, 1, "missing_required_column");
    assert_eq!(missing.field.as_deref(), Some("frametime"));

    let duplicate_columns = b"fps,frametime,fps\n60,16.67,60\n";
    let failure = parse_log(duplicate_columns, Some("bad.csv")).unwrap_err();
    let duplicate = issue(&failure, 1, "duplicate_column");
    assert_eq!(duplicate.column, Some(3));
}

#[test]
fn mangohud_accepts_blank_optional_cells_and_no_metadata_block() {
    let input = b"fps,frametime,gpu_load,elapsed\n60,16.6667,50,0\n61,16.3934,,16393400\n";
    let parsed = parse_log(input, Some("minimal.csv")).expect("blank optional cell is allowed");
    assert_eq!(parsed.per_frame_rows(), Some(2));
    assert!(parsed.metadata.fields.is_empty());

    let frames = parsed.frames().unwrap();
    assert_eq!(
        frames.column(ColumnId::GpuLoadPct).unwrap(),
        &[Some(50.0), None]
    );
    assert_eq!(frames.present_count(ColumnId::GpuLoadPct), 1);
    assert_eq!(frames.present_count(ColumnId::ElapsedNs), 2);
}

#[test]
fn mangohud_accepts_crlf_and_utf8_bom_at_the_start() {
    let input = b"\xEF\xBB\xBFos,cpu\r\nTestOS,TestCPU\r\nfps,frametime\r\n60,16.6667\r\n";
    let parsed = parse_log(input, Some("bom.csv")).expect("BOM/CRLF log should parse");
    assert_eq!(parsed.metadata.fields.get("os").unwrap(), "TestOS");
    assert_eq!(parsed.per_frame_rows(), Some(1));
}

#[test]
fn parser_issues_are_capped_with_a_clear_final_issue() {
    let mut input = String::from("fps,frametime\n");
    for _ in 0..150 {
        input.push_str("60,oops\n");
    }
    let failure = MangohudFramesParser
        .parse(input.as_bytes())
        .expect_err("all rows are malformed");
    assert_eq!(failure.issues.len(), MAX_ISSUES + 1);
    let last = failure.issues.last().unwrap();
    assert_eq!(last.code, "too_many_errors");
    assert!(last.message.contains("50 additional error(s) omitted"));
}

#[test]
fn summary_parser_is_never_guessed() {
    let direct = MangohudSummaryParser
        .parse(b"whatever,a,summary,looks,like\n1,2,3,4,5\n")
        .expect_err("summary parser must remain a stub");
    assert_eq!(direct.parser, Some(ParserId::MangohudSummary));
    assert_eq!(direct.issues.len(), 1);
    assert_eq!(direct.issues[0].code, "not_implemented");
    assert_eq!(direct.issues[0].message, NOT_IMPLEMENTED_MESSAGE);

    let routed = parse_log(
        b"some,unknown,summary\n1,2,3\n",
        Some("victory_2026-12-11_15-07-05_summary.csv"),
    )
    .expect_err("a _summary.csv hint routes to the stub");
    assert_eq!(routed.parser, Some(ParserId::MangohudSummary));
    assert_eq!(routed.issues[0].code, "not_implemented");
    assert!(
        routed.issues[0]
            .message
            .contains("no summary sample was provided")
    );

    // Detection is header-first: a real per-frame log keeps working even if its
    // filename happens to end in _summary.csv.
    let parsed = parse_log(
        b"os,cpu\nTestOS,TestCPU\nfps,frametime\n60,16.6667\n",
        Some("misleading_summary.csv"),
    )
    .expect("frame header wins over filename hint");
    assert_eq!(parsed.parser, ParserId::MangohudFrames);
}

#[test]
fn unknown_and_empty_files_are_rejected_without_partial_data() {
    let unknown = parse_log(b"hello,world\n1,2\n", None).expect_err("unknown format");
    assert_eq!(unknown.parser, None);
    assert_eq!(unknown.issues.len(), 1);
    assert_eq!(unknown.issues[0].code, "unknown_format");

    let empty = parse_log(b"", None).expect_err("empty file");
    assert_eq!(empty.issues[0].code, "unknown_format");

    let header_only = parse_log(b"fps,frametime\n", Some("empty_log.csv")).unwrap_err();
    assert_eq!(header_only.parser, Some(ParserId::MangohudFrames));
    assert_eq!(header_only.issues[0].code, "no_frames");
    assert_eq!(header_only.issues[0].line, Some(1));
}

#[test]
fn buildwatch_json_syntax_errors_carry_line_and_column() {
    let failure = parse_log(br#"{"title": "x", "specs": }"#, Some("broken.json")).unwrap_err();
    assert_eq!(failure.parser, Some(ParserId::Buildwatch));
    let issue = &failure.issues[0];
    assert_eq!(issue.code, "invalid_json");
    assert_eq!(issue.line, Some(1));
    assert!(issue.column.is_some());
}

#[test]
fn buildwatch_schema_errors_name_the_field_and_are_not_partial() {
    let value = serde_json::json!({
        "title": "Broken benchmark",
        "specs": {"gpu": "Test GPU", "resolution": "1920x1080"},
        "performance": {
            "targetFps": 30,
            "bars": [
                {"label": "Average", "value": 31.0},
                {"label": "1% Low", "value": 0.0}
            ]
        },
        "frameTime": {"totalFrames": 100, "medianMs": 33.0, "p95Ms": "forty", "p99Ms": 50.0},
        "meta": {"valid": "yes"}
    });
    let bytes = serde_json::to_vec(&value).unwrap();
    let failure = parse_log(&bytes, Some("broken.json")).unwrap_err();
    assert_eq!(failure.parser, Some(ParserId::Buildwatch));

    let fields: Vec<&str> = failure
        .issues
        .iter()
        .filter_map(|issue| issue.field.as_deref())
        .collect();
    assert!(fields.contains(&"/performance/bars/1/value"), "{fields:?}");
    assert!(fields.contains(&"/performance/bars"), "{fields:?}");
    assert!(fields.contains(&"/frameTime/p95Ms"), "{fields:?}");
    assert!(fields.contains(&"/meta/valid"), "{fields:?}");

    let missing_bar_count = failure
        .issues
        .iter()
        .filter(|issue| issue.code == "missing_bar")
        .count();
    assert_eq!(missing_bar_count, 2, "missing 1% Low and 0.1% Low");
    assert!(failure.issues.iter().any(|issue| issue.field.as_deref()
        == Some("/performance/bars/1/value")
        && issue.code == "invalid_value"));

    // A valid document wrapped in an array is not a BuildWatch object.
    let array_failure = BuildwatchParser
        .parse(b"[]")
        .expect_err("array is not an object");
    assert!(array_failure.issues[0].field.as_deref() == Some("/"));
}

#[test]
fn buildwatch_reports_validity_and_resolution_warnings_without_failing() {
    let mut value: serde_json::Value = serde_json::from_slice(BUILDWATCH_SAMPLE).unwrap();
    value["meta"]["valid"] = serde_json::Value::Bool(false);
    value["meta"]["warnings"] = serde_json::json!(["short run"]);
    value["specs"]["resolution"] = serde_json::Value::String("unknown".to_string());
    let bytes = serde_json::to_vec(&value).unwrap();
    let parsed = parse_log(&bytes, Some("warned.json")).expect("warning-only changes still parse");

    assert_eq!(parsed.aggregate().unwrap().reported_valid, Some(false));
    assert_eq!(
        parsed.aggregate().unwrap().reported_warnings,
        vec!["short run".to_string()]
    );
    assert_eq!(parsed.metadata.warnings.len(), 3);
    assert!(parsed.metadata.warnings[0].contains("could not be parsed into width and height"));
    assert!(parsed.metadata.warnings[1].contains("valid=false"));
    assert!(parsed.metadata.warnings[2].contains("BuildWatch reported warning: short run"));
    assert!(!parsed.metadata.fields.contains_key("resolution_width"));
}

#[test]
fn fixture_constants_are_the_expected_sizes() {
    assert_eq!(MANGOHUD_SAMPLE.len(), 1_597_875);
    assert_eq!(VICTORY_FRAME_LOG.len(), 2_310_424);
    assert_eq!(BUILDWATCH_SAMPLE.len(), 2_618);
}

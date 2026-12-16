#![allow(dead_code)]

use portwatch_server::model::{MetricMethod, Tagged};
use portwatch_server::parsers::{ParsedLog, parse_log};

pub const MANGOHUD_SAMPLE: &[u8] = include_bytes!("../fixtures/mangohud_sample.csv");
pub const VICTORY_FRAME_LOG: &[u8] = include_bytes!("../fixtures/victory_2026-12-11_15-07-05.csv");
pub const BUILDWATCH_SAMPLE: &[u8] = include_bytes!("../fixtures/buildwatch_benchmark.json");

pub fn parse_mangohud_sample() -> ParsedLog {
    parse_log(MANGOHUD_SAMPLE, Some("mangohud_sample.csv")).expect("fixture must parse")
}

pub fn parse_victory_frame_log() -> ParsedLog {
    parse_log(VICTORY_FRAME_LOG, Some("victory_2026-12-11_15-07-05.csv"))
        .expect("fixture must parse")
}

pub fn parse_buildwatch_sample() -> ParsedLog {
    parse_log(BUILDWATCH_SAMPLE, Some("buildwatch_benchmark.json")).expect("fixture must parse")
}

/// Assert a tagged f64 metric matches an independently computed expected value.
pub fn assert_tagged_f64(
    label: &str,
    actual: &Option<Tagged<f64>>,
    expected: f64,
    method: MetricMethod,
) {
    let actual = actual
        .as_ref()
        .unwrap_or_else(|| panic!("{label}: expected Some({expected}), found None"));
    assert_eq!(actual.method, method, "{label}: unexpected method");
    let tolerance = expected.abs().max(1.0) * 1e-10;
    assert!(
        (actual.value - expected).abs() <= tolerance,
        "{label}: expected {expected}, found {}",
        actual.value
    );
}

pub fn assert_tagged_u64(
    label: &str,
    actual: &Option<Tagged<u64>>,
    expected: u64,
    method: MetricMethod,
) {
    let actual = actual
        .as_ref()
        .unwrap_or_else(|| panic!("{label}: expected Some({expected}), found None"));
    assert_eq!(actual.method, method, "{label}: unexpected method");
    assert_eq!(actual.value, expected, "{label}: unexpected value");
}

mod common;

use std::collections::BTreeMap;

use common::{parse_mangohud_sample, parse_victory_frame_log};
use portwatch_server::series::{
    ColumnId, FrameLog, SERIES_ENCODING, SeriesError, decode_series, encode_series,
};

fn sample_log() -> FrameLog {
    let mut columns = BTreeMap::new();
    columns.insert(ColumnId::Fps, vec![Some(60.0), Some(30.0), Some(120.0)]);
    columns.insert(
        ColumnId::FrametimeMs,
        vec![Some(16.6667), Some(33.3333), Some(8.3333)],
    );
    columns.insert(ColumnId::GpuLoadPct, vec![Some(50.0), None, Some(75.5)]);
    columns.insert(
        ColumnId::ElapsedNs,
        vec![None, Some(0.0), Some(1_000_000.0)],
    );
    FrameLog::new(3, columns).unwrap()
}

#[test]
fn series_encoding_round_trips_with_nan_for_missing_optional_values() {
    assert_eq!(SERIES_ENCODING, "pw-series-v1");
    let log = sample_log();
    let bytes = encode_series(&log).expect("encode");

    assert_eq!(&bytes[0..4], b"PWS1");
    let header_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let header = std::str::from_utf8(&bytes[8..8 + header_len]).unwrap();
    assert!(header.contains("\"row_count\":3"));
    // Columns are emitted in ColumnId order: Fps, FrametimeMs, GpuLoadPct, ElapsedNs.
    assert!(header.find("fps").unwrap() < header.find("frametime_ms").unwrap());
    assert!(header.find("frametime_ms").unwrap() < header.find("gpu_load_pct").unwrap());
    assert!(header.find("gpu_load_pct").unwrap() < header.find("elapsed_ns").unwrap());

    let decoded = decode_series(&bytes).expect("decode");
    assert_eq!(decoded, log);
    assert_eq!(decoded.column(ColumnId::GpuLoadPct).unwrap()[1], None);
    assert_eq!(decoded.column(ColumnId::ElapsedNs).unwrap()[0], None);
}

#[test]
fn fixture_frame_logs_round_trip_through_the_series_encoding() {
    for parsed in [parse_mangohud_sample(), parse_victory_frame_log()] {
        let frames = parsed.frames().unwrap();
        let bytes = encode_series(frames).expect("encode fixture");
        let decoded = decode_series(&bytes).expect("decode fixture");
        assert_eq!(decoded.row_count(), frames.row_count());
        assert_eq!(
            decoded.columns().collect::<Vec<_>>(),
            frames.columns().collect::<Vec<_>>()
        );
        for column in frames.columns() {
            assert_eq!(decoded.column(column), frames.column(column), "{column:?}");
        }
    }
}

#[test]
fn series_decoding_rejects_corrupt_input() {
    let bytes = encode_series(&sample_log()).unwrap();

    assert!(matches!(
        decode_series(b"PW"),
        Err(SeriesError::InvalidEncoding(_))
    ));
    assert!(matches!(
        decode_series(b"NOPE\x00\x00\x00\x00"),
        Err(SeriesError::InvalidEncoding(_))
    ));

    let mut bad_length = bytes.clone();
    bad_length[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        decode_series(&bad_length),
        Err(SeriesError::InvalidEncoding(_))
    ));

    let mut truncated = bytes.clone();
    truncated.pop();
    assert!(matches!(
        decode_series(&truncated),
        Err(SeriesError::InvalidEncoding(_))
    ));

    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(matches!(
        decode_series(&trailing),
        Err(SeriesError::InvalidEncoding(_))
    ));

    // Non-finite optional values that are not the encoding's NaN marker (here
    // positive infinity in the first payload f64) fail validation.
    let header_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let data_start = 8 + header_len;
    let mut infinite = bytes.clone();
    infinite[data_start..data_start + 8].copy_from_slice(&f64::INFINITY.to_le_bytes());
    assert!(matches!(
        decode_series(&infinite),
        Err(SeriesError::NonFiniteValue { .. })
    ));
}

fn header_with(header_json: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"PWS1");
    out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    out.extend_from_slice(header_json.as_bytes());
    out.extend_from_slice(payload);
    out
}

#[test]
fn series_decoding_validates_header_and_required_columns() {
    let one = 60.0f64.to_le_bytes();

    assert!(matches!(
        decode_series(&header_with(r#"{"row_count":0,"columns":[]}"#, &[])),
        Err(SeriesError::RowCountZero)
    ));

    assert!(matches!(
        decode_series(&header_with(
            r#"{"row_count":1,"columns":["fps","fps"]}"#,
            &[one, one].concat()
        )),
        Err(SeriesError::InvalidEncoding(_))
    ));

    assert!(matches!(
        decode_series(&header_with(
            r#"{"row_count":1,"columns":["not_a_column"]}"#,
            &one
        )),
        Err(SeriesError::InvalidEncoding(_))
    ));

    // Missing required frametime column.
    let only_fps = [
        one.as_slice(),
        // Eventual payload is not reached because header validation runs first.
    ]
    .concat();
    assert!(matches!(
        decode_series(&header_with(
            r#"{"row_count":1,"columns":["fps"]}"#,
            &only_fps
        )),
        Err(SeriesError::MissingRequiredColumn(_))
    ));

    // Required value encoded as NaN is missing, not a valid frame.
    let nan = f64::NAN.to_le_bytes();
    assert!(matches!(
        decode_series(&header_with(
            r#"{"row_count":1,"columns":["fps","frametime_ms"]}"#,
            &[nan.as_slice(), one.as_slice()].concat()
        )),
        Err(SeriesError::MissingRequiredValue { .. })
    ));

    // Non-positive required value.
    let zero = 0.0f64.to_le_bytes();
    assert!(matches!(
        decode_series(&header_with(
            r#"{"row_count":1,"columns":["fps","frametime_ms"]}"#,
            &[one.as_slice(), zero.as_slice()].concat()
        )),
        Err(SeriesError::NonPositiveRequiredValue { .. })
    ));
}

#[test]
fn frame_log_validation_rejects_bad_shapes() {
    let mut missing_required = BTreeMap::new();
    missing_required.insert(ColumnId::Fps, vec![Some(60.0)]);
    assert!(matches!(
        FrameLog::new(1, missing_required),
        Err(SeriesError::MissingRequiredColumn(_))
    ));

    let mut wrong_length = BTreeMap::new();
    wrong_length.insert(ColumnId::Fps, vec![Some(60.0)]);
    wrong_length.insert(ColumnId::FrametimeMs, vec![Some(16.0), Some(17.0)]);
    assert!(matches!(
        FrameLog::new(2, wrong_length),
        Err(SeriesError::RowCountMismatch { .. })
    ));

    let mut zero_rows = BTreeMap::new();
    zero_rows.insert(ColumnId::Fps, vec![]);
    zero_rows.insert(ColumnId::FrametimeMs, vec![]);
    assert!(matches!(
        FrameLog::new(0, zero_rows),
        Err(SeriesError::RowCountZero)
    ));
}

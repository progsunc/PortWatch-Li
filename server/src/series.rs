//! Columnar frame series and its versioned binary encoding.
//!
//! Phase 1 stores the parsed series in an in-memory columnar form and provides
//! the `pw-series-v1` encoding used by the `run_log_data.series_blob` column.
//! Missing optional values are represented as NaN on disk; required columns
//! (fps and frametime) may not contain missing or non-finite values.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const SERIES_ENCODING: &str = "pw-series-v1";
const MAGIC: &[u8; 4] = b"PWS1";

/// Columns recognised in a MangoHud per-frame CSV header. Unknown columns are
/// ignored by the metric engine; the raw file is retained unmodified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnId {
    Fps,
    FrametimeMs,
    CpuLoadPct,
    CpuPowerW,
    GpuLoadPct,
    CpuTempC,
    GpuTempC,
    GpuCoreClockMhz,
    GpuMemClockMhz,
    GpuVramUsedGib,
    GpuPowerW,
    RamUsedGib,
    SwapUsedGib,
    ProcessRssGib,
    CpuMhz,
    ElapsedNs,
}

pub const ALL_COLUMNS: [ColumnId; 16] = [
    ColumnId::Fps,
    ColumnId::FrametimeMs,
    ColumnId::CpuLoadPct,
    ColumnId::CpuPowerW,
    ColumnId::GpuLoadPct,
    ColumnId::CpuTempC,
    ColumnId::GpuTempC,
    ColumnId::GpuCoreClockMhz,
    ColumnId::GpuMemClockMhz,
    ColumnId::GpuVramUsedGib,
    ColumnId::GpuPowerW,
    ColumnId::RamUsedGib,
    ColumnId::SwapUsedGib,
    ColumnId::ProcessRssGib,
    ColumnId::CpuMhz,
    ColumnId::ElapsedNs,
];

impl ColumnId {
    /// The exact MangoHud CSV header name.
    pub const fn header_name(self) -> &'static str {
        match self {
            Self::Fps => "fps",
            Self::FrametimeMs => "frametime",
            Self::CpuLoadPct => "cpu_load",
            Self::CpuPowerW => "cpu_power",
            Self::GpuLoadPct => "gpu_load",
            Self::CpuTempC => "cpu_temp",
            Self::GpuTempC => "gpu_temp",
            Self::GpuCoreClockMhz => "gpu_core_clock",
            Self::GpuMemClockMhz => "gpu_mem_clock",
            Self::GpuVramUsedGib => "gpu_vram_used",
            Self::GpuPowerW => "gpu_power",
            Self::RamUsedGib => "ram_used",
            Self::SwapUsedGib => "swap_used",
            Self::ProcessRssGib => "process_rss",
            Self::CpuMhz => "cpu_mhz",
            Self::ElapsedNs => "elapsed",
        }
    }

    pub fn from_header(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase();
        ALL_COLUMNS
            .into_iter()
            .find(|column| column.header_name() == name)
    }

    pub const fn unit(self) -> &'static str {
        match self {
            Self::Fps => "fps",
            Self::FrametimeMs => "ms",
            Self::CpuLoadPct | Self::GpuLoadPct => "%",
            Self::CpuPowerW | Self::GpuPowerW => "W",
            Self::CpuTempC | Self::GpuTempC => "degC",
            Self::GpuCoreClockMhz | Self::GpuMemClockMhz | Self::CpuMhz => "MHz",
            Self::GpuVramUsedGib | Self::RamUsedGib | Self::SwapUsedGib | Self::ProcessRssGib => {
                "GiB"
            }
            Self::ElapsedNs => "ns",
        }
    }

    pub const fn is_required(self) -> bool {
        matches!(self, Self::Fps | Self::FrametimeMs)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SeriesError {
    InvalidEncoding(String),
    InvalidColumn(String),
    RowCountZero,
    RowCountMismatch {
        column: String,
        expected: usize,
        actual: usize,
    },
    MissingRequiredColumn(String),
    MissingRequiredValue {
        column: String,
        row: usize,
    },
    NonFiniteValue {
        column: String,
        row: usize,
        value: f64,
    },
    NonPositiveRequiredValue {
        column: String,
        row: usize,
        value: f64,
    },
}

impl fmt::Display for SeriesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(message) => write!(f, "invalid series encoding: {message}"),
            Self::InvalidColumn(column) => write!(f, "unknown series column: {column}"),
            Self::RowCountZero => write!(f, "a frame series must contain at least one row"),
            Self::RowCountMismatch {
                column,
                expected,
                actual,
            } => write!(f, "column {column} has {actual} rows, expected {expected}"),
            Self::MissingRequiredColumn(column) => {
                write!(f, "required column {column} is missing")
            }
            Self::MissingRequiredValue { column, row } => {
                write!(f, "required column {column} has no value at row {row}")
            }
            Self::NonFiniteValue { column, row, value } => write!(
                f,
                "column {column} has a non-finite value ({value}) at row {row}"
            ),
            Self::NonPositiveRequiredValue { column, row, value } => write!(
                f,
                "required column {column} must be greater than 0, found {value} at row {row}"
            ),
        }
    }
}

impl std::error::Error for SeriesError {}

/// Parsed timestamps for one log, stored by column.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameLog {
    row_count: usize,
    columns: BTreeMap<ColumnId, Vec<Option<f64>>>,
}

impl FrameLog {
    /// Build a validated frame series. Required columns (`fps` and
    /// `frametime`) must be present, complete and positive; every present value
    /// must be finite.
    pub fn new(
        row_count: usize,
        columns: BTreeMap<ColumnId, Vec<Option<f64>>>,
    ) -> Result<Self, SeriesError> {
        if row_count == 0 {
            return Err(SeriesError::RowCountZero);
        }

        for column in ALL_COLUMNS {
            if column.is_required() && !columns.contains_key(&column) {
                return Err(SeriesError::MissingRequiredColumn(
                    column.header_name().to_string(),
                ));
            }
        }

        for (column, values) in &columns {
            if values.len() != row_count {
                return Err(SeriesError::RowCountMismatch {
                    column: column.header_name().to_string(),
                    expected: row_count,
                    actual: values.len(),
                });
            }
            for (row, value) in values.iter().enumerate() {
                match value {
                    Some(v) if !v.is_finite() => {
                        return Err(SeriesError::NonFiniteValue {
                            column: column.header_name().to_string(),
                            row,
                            value: *v,
                        });
                    }
                    Some(v) if column.is_required() && *v <= 0.0 => {
                        return Err(SeriesError::NonPositiveRequiredValue {
                            column: column.header_name().to_string(),
                            row,
                            value: *v,
                        });
                    }
                    None if column.is_required() => {
                        return Err(SeriesError::MissingRequiredValue {
                            column: column.header_name().to_string(),
                            row,
                        });
                    }
                    _ => {}
                }
            }
        }

        Ok(Self { row_count, columns })
    }

    pub fn row_count(&self) -> usize {
        self.row_count
    }

    pub fn column(&self, column: ColumnId) -> Option<&[Option<f64>]> {
        self.columns.get(&column).map(Vec::as_slice)
    }

    pub fn has_column(&self, column: ColumnId) -> bool {
        self.columns.contains_key(&column)
    }

    /// All non-missing values of a column, in row order.
    pub fn present_values(&self, column: ColumnId) -> Vec<f64> {
        self.column(column)
            .map(|values| values.iter().filter_map(|value| *value).collect())
            .unwrap_or_default()
    }

    pub fn present_count(&self, column: ColumnId) -> usize {
        self.column(column)
            .map(|values| values.iter().filter(|value| value.is_some()).count())
            .unwrap_or(0)
    }

    /// Values of a required column. Parser- and decoder-constructed logs always
    /// have complete required columns.
    pub fn required_values(&self, column: ColumnId) -> Option<Vec<f64>> {
        let values = self.column(column)?;
        values.iter().copied().collect()
    }

    pub fn columns(&self) -> impl Iterator<Item = ColumnId> + '_ {
        self.columns.keys().copied()
    }
}

#[derive(Serialize, Deserialize)]
struct SeriesHeader {
    row_count: usize,
    columns: Vec<ColumnId>,
}

/// Encode a frame series as `pw-series-v1`.
///
/// Layout: `PWS1` (4 bytes) | header length (u32 LE) | UTF-8 JSON header |
/// for each header column, `row_count` little-endian f64 values. NaN marks a
/// missing optional value.
pub fn encode_series(log: &FrameLog) -> Result<Vec<u8>, SeriesError> {
    // Re-validate in case the log was constructed outside this module.
    let check = FrameLog::new(log.row_count, log.columns.clone())?;
    let header = SeriesHeader {
        row_count: check.row_count,
        columns: check.columns.keys().copied().collect(),
    };
    let header_bytes = serde_json::to_vec(&header)
        .map_err(|error| SeriesError::InvalidEncoding(error.to_string()))?;
    let header_len = u32::try_from(header_bytes.len())
        .map_err(|_| SeriesError::InvalidEncoding("series header is too large".into()))?;

    let mut out =
        Vec::with_capacity(8 + header_bytes.len() + check.row_count * check.columns.len() * 8);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&header_len.to_le_bytes());
    out.extend_from_slice(&header_bytes);

    for values in check.columns.values() {
        for value in values {
            out.extend_from_slice(&value.unwrap_or(f64::NAN).to_le_bytes());
        }
    }
    Ok(out)
}

/// Decode a `pw-series-v1` frame series and validate its contents.
pub fn decode_series(bytes: &[u8]) -> Result<FrameLog, SeriesError> {
    if bytes.len() < 8 {
        return Err(SeriesError::InvalidEncoding(
            "input is shorter than the series preamble".into(),
        ));
    }
    if &bytes[0..4] != MAGIC {
        return Err(SeriesError::InvalidEncoding(
            "bad magic or unsupported series version".into(),
        ));
    }
    let header_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let data_start = 8usize
        .checked_add(header_len)
        .ok_or_else(|| SeriesError::InvalidEncoding("header length overflow".into()))?;
    if data_start > bytes.len() {
        return Err(SeriesError::InvalidEncoding(
            "series header extends past the end of the input".into(),
        ));
    }
    let header: SeriesHeader = serde_json::from_slice(&bytes[8..data_start])
        .map_err(|error| SeriesError::InvalidEncoding(format!("bad series header: {error}")))?;
    if header.row_count == 0 {
        return Err(SeriesError::RowCountZero);
    }

    let mut seen = std::collections::BTreeSet::new();
    for column in &header.columns {
        if !seen.insert(*column) {
            return Err(SeriesError::InvalidEncoding(format!(
                "duplicate column {}",
                column.header_name()
            )));
        }
    }

    let expected_payload = header
        .row_count
        .checked_mul(header.columns.len())
        .and_then(|count| count.checked_mul(8))
        .ok_or_else(|| SeriesError::InvalidEncoding("series length overflow".into()))?;
    let actual_payload = bytes.len() - data_start;
    if actual_payload != expected_payload {
        return Err(SeriesError::InvalidEncoding(format!(
            "payload is {actual_payload} bytes, expected {expected_payload}"
        )));
    }

    let mut columns = BTreeMap::new();
    let mut cursor = data_start;
    for column in header.columns {
        let mut values = Vec::with_capacity(header.row_count);
        for _ in 0..header.row_count {
            let raw: [u8; 8] = bytes[cursor..cursor + 8]
                .try_into()
                .map_err(|_| SeriesError::InvalidEncoding("truncated column data".into()))?;
            cursor += 8;
            let value = f64::from_le_bytes(raw);
            if value.is_nan() {
                values.push(None);
            } else {
                values.push(Some(value));
            }
        }
        columns.insert(column, values);
    }

    FrameLog::new(header.row_count, columns)
}

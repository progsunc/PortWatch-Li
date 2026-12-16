//! Metric computation from parsed logs.
//!
//! Definitions (published by `/api/method` in later phases):
//! * Average FPS is throughput: frames / elapsed duration. Duration is the
//!   elapsed timestamp span (nanoseconds in MangoHud logs) when every frame has
//!   an `elapsed` value and the span is positive; otherwise it falls back to
//!   the sum of frametimes. The arithmetic mean of the `fps` column is kept as a
//!   clearly labelled secondary value.
//! * 1% / 0.1% low: arithmetic mean of the instantaneous FPS (1000/frametime)
//!   of the slowest `ceil(N * 1%)` / `ceil(N * 0.1%)` frames.
//! * Frametime percentiles (p50, p95, p99) use linear interpolation (R-7).
//! * Stutter: a frame whose frametime is greater than 2x the median of the
//!   previous up to 120 frames, evaluated from the 31st frame onward (at least
//!   30 prior frames are required). Undefined for logs with fewer than 31
//!   frames.
//! * Frametime variance is population variance in ms^2.
//! * Frames over 1 s counts frametimes strictly greater than 1000 ms.
//! * Longest stall is the maximum frametime. For BuildWatch this is the
//!   reported `longestMs`, tagged BuildWatch-reported.
//! * Loads are means over non-missing values; memory, temperatures and clocks
//!   use peaks, with clock means kept alongside peaks. Missing cells reduce the
//!   coverage reported in `coverage`.
//!
//! BuildWatch values are carried through as BuildWatch-reported; none of them
//! are recomputed or described as log-measured.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{MetricMethod, Tagged};
use crate::parsers::{AggregateBenchmark, ParsedData, ParsedLog};
use crate::series::{ALL_COLUMNS, ColumnId, FrameLog};

pub const METRICS_VERSION: &str = "metrics-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricCoverage {
    pub present: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RunMetrics {
    /// Primary average FPS: frames / elapsed duration (throughput).
    pub average_fps: Option<Tagged<f64>>,
    /// Secondary, clearly labelled value: arithmetic mean of the `fps` column.
    pub fps_column_mean: Option<Tagged<f64>>,
    pub one_percent_low_fps: Option<Tagged<f64>>,
    pub point_one_percent_low_fps: Option<Tagged<f64>>,
    pub frametime_p50_ms: Option<Tagged<f64>>,
    pub frametime_p95_ms: Option<Tagged<f64>>,
    pub frametime_p99_ms: Option<Tagged<f64>>,
    pub stutter_count: Option<Tagged<u64>>,
    pub frametime_variance_ms2: Option<Tagged<f64>>,
    /// Number of per-frame rows. Present only for per-frame logs; aggregate-only
    /// logs leave this None. Contract: `frame_count` is never populated from
    /// BuildWatch's `totalFrames`.
    pub frame_count: Option<Tagged<u64>>,
    /// BuildWatch's reported `totalFrames`, kept separate from `frame_count`.
    pub reported_total_frames: Option<Tagged<u64>>,
    pub duration_s: Option<Tagged<f64>>,
    /// Display-only metric; it does not feed the stability score.
    pub frames_over_1s: Option<Tagged<u64>>,
    /// Display-only metric; it does not feed the stability score.
    pub longest_stall_ms: Option<Tagged<f64>>,
    pub avg_cpu_load_pct: Option<Tagged<f64>>,
    pub avg_gpu_load_pct: Option<Tagged<f64>>,
    pub vram_peak_gib: Option<Tagged<f64>>,
    pub ram_peak_gib: Option<Tagged<f64>>,
    pub cpu_temp_peak_c: Option<Tagged<f64>>,
    pub gpu_temp_peak_c: Option<Tagged<f64>>,
    pub gpu_core_clock_avg_mhz: Option<Tagged<f64>>,
    pub gpu_core_clock_peak_mhz: Option<Tagged<f64>>,
    pub gpu_mem_clock_avg_mhz: Option<Tagged<f64>>,
    pub gpu_mem_clock_peak_mhz: Option<Tagged<f64>>,
    pub cpu_clock_avg_mhz: Option<Tagged<f64>>,
    pub cpu_clock_peak_mhz: Option<Tagged<f64>>,
    /// Non-missing value counts for optional columns, keyed by CSV header name.
    pub coverage: BTreeMap<String, MetricCoverage>,
}

/// Compute all metrics for a parsed log. Values that the log does not provide
/// remain `None`; nothing is estimated.
pub fn compute_metrics(parsed: &ParsedLog) -> RunMetrics {
    match &parsed.data {
        ParsedData::Frames(frames) => compute_frame_metrics(frames),
        ParsedData::Aggregate(aggregate) => compute_aggregate_metrics(aggregate),
    }
}

fn latency_percentile(sorted: &[f64], fraction: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    let position = (sorted.len() - 1) as f64 * fraction;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    let weight = position - lower as f64;
    sorted[lower] + (sorted[upper] - sorted[lower]) * weight
}

fn low_fps(frametimes: &[f64], fraction: f64) -> Option<f64> {
    if frametimes.is_empty() {
        return None;
    }
    let count = ((frametimes.len() as f64 * fraction).ceil() as usize).max(1);
    let mut slowest = frametimes.to_vec();
    // Slowest frames first: largest frametime has the lowest instantaneous FPS.
    slowest.sort_by(|left, right| right.total_cmp(left));
    let selected = &slowest[..count.min(slowest.len())];
    let mean_instantaneous_fps = selected
        .iter()
        .map(|frametime| 1000.0 / frametime)
        .sum::<f64>()
        / selected.len() as f64;
    Some(mean_instantaneous_fps)
}

fn median_of_sorted(sorted: &[f64]) -> f64 {
    let length = sorted.len();
    debug_assert!(length > 0);
    if length % 2 == 1 {
        sorted[length / 2]
    } else {
        (sorted[length / 2 - 1] + sorted[length / 2]) / 2.0
    }
}

/// Stutter count per the published definition. Returns None for fewer than 31
/// frames because no frame then has at least 30 preceding frames.
pub fn count_stutters(frametimes: &[f64]) -> Option<u64> {
    if frametimes.len() < 31 {
        return None;
    }
    let mut count = 0u64;
    for index in 30..frametimes.len() {
        let start = index.saturating_sub(120);
        let mut window = frametimes[start..index].to_vec();
        window.sort_by(f64::total_cmp);
        let median = median_of_sorted(&window);
        if frametimes[index] > 2.0 * median {
            count += 1;
        }
    }
    Some(count)
}

fn mean_present(frames: &FrameLog, column: ColumnId) -> Option<Tagged<f64>> {
    let values = frames.present_values(column);
    if values.is_empty() {
        return None;
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    Some(Tagged::new(mean, MetricMethod::LogMeasured))
}

fn peak_present(frames: &FrameLog, column: ColumnId) -> Option<Tagged<f64>> {
    frames
        .present_values(column)
        .into_iter()
        .reduce(f64::max)
        .map(|peak| Tagged::new(peak, MetricMethod::LogMeasured))
}

fn compute_frame_metrics(frames: &FrameLog) -> RunMetrics {
    let Some(frametimes) = frames.required_values(ColumnId::FrametimeMs) else {
        return RunMetrics::default();
    };
    let Some(fps_values) = frames.required_values(ColumnId::Fps) else {
        return RunMetrics::default();
    };
    if frametimes.is_empty() {
        return RunMetrics::default();
    }

    let measured = MetricMethod::LogMeasured;
    let row_count = frames.row_count();
    let frame_count = row_count as f64;
    let sum_frametimes_ms: f64 = frametimes.iter().sum();
    let mean_frametime_ms = sum_frametimes_ms / frame_count;

    // Elapsed span, only when every row has an elapsed value and the span is
    // positive. The parser has already checked that elapsed is non-decreasing.
    let elapsed_span_ns = frames
        .column(ColumnId::ElapsedNs)
        .and_then(|values| values.iter().copied().collect::<Option<Vec<f64>>>())
        .and_then(|values| {
            if values.len() >= 2 {
                let span = values[values.len() - 1] - values[0];
                (span > 0.0).then_some(span)
            } else {
                None
            }
        });

    let duration_s = match elapsed_span_ns {
        Some(span_ns) => span_ns / 1_000_000_000.0,
        None => sum_frametimes_ms / 1000.0,
    };

    let average_fps = (duration_s > 0.0).then(|| Tagged::new(frame_count / duration_s, measured));
    let fps_column_mean = Tagged::new(fps_values.iter().sum::<f64>() / frame_count, measured);

    let mut sorted_frametimes = frametimes.clone();
    sorted_frametimes.sort_by(f64::total_cmp);

    let variance = frametimes
        .iter()
        .map(|value| {
            let difference = value - mean_frametime_ms;
            difference * difference
        })
        .sum::<f64>()
        / frame_count;

    let longest_stall_ms = sorted_frametimes.last().copied();

    let mut coverage = BTreeMap::new();
    for column in ALL_COLUMNS {
        if column.is_required() || frames.has_column(column) {
            coverage.insert(
                column.header_name().to_string(),
                MetricCoverage {
                    present: frames.present_count(column) as u64,
                    total: row_count as u64,
                },
            );
        }
    }

    RunMetrics {
        average_fps: average_fps.clone(),
        fps_column_mean: Some(fps_column_mean),
        one_percent_low_fps: low_fps(&frametimes, 0.01).map(|value| Tagged::new(value, measured)),
        point_one_percent_low_fps: low_fps(&frametimes, 0.001)
            .map(|value| Tagged::new(value, measured)),
        frametime_p50_ms: Some(Tagged::new(
            latency_percentile(&sorted_frametimes, 0.50),
            measured,
        )),
        frametime_p95_ms: Some(Tagged::new(
            latency_percentile(&sorted_frametimes, 0.95),
            measured,
        )),
        frametime_p99_ms: Some(Tagged::new(
            latency_percentile(&sorted_frametimes, 0.99),
            measured,
        )),
        stutter_count: count_stutters(&frametimes).map(|value| Tagged::new(value, measured)),
        frametime_variance_ms2: Some(Tagged::new(variance, measured)),
        frame_count: Some(Tagged::new(row_count as u64, measured)),
        reported_total_frames: None,
        duration_s: Some(Tagged::new(duration_s, measured)),
        frames_over_1s: Some(Tagged::new(
            frametimes.iter().filter(|value| **value > 1000.0).count() as u64,
            measured,
        )),
        longest_stall_ms: longest_stall_ms.map(|value| Tagged::new(value, measured)),
        avg_cpu_load_pct: mean_present(frames, ColumnId::CpuLoadPct),
        avg_gpu_load_pct: mean_present(frames, ColumnId::GpuLoadPct),
        vram_peak_gib: peak_present(frames, ColumnId::GpuVramUsedGib),
        ram_peak_gib: peak_present(frames, ColumnId::RamUsedGib),
        cpu_temp_peak_c: peak_present(frames, ColumnId::CpuTempC),
        gpu_temp_peak_c: peak_present(frames, ColumnId::GpuTempC),
        gpu_core_clock_avg_mhz: mean_present(frames, ColumnId::GpuCoreClockMhz),
        gpu_core_clock_peak_mhz: peak_present(frames, ColumnId::GpuCoreClockMhz),
        gpu_mem_clock_avg_mhz: mean_present(frames, ColumnId::GpuMemClockMhz),
        gpu_mem_clock_peak_mhz: peak_present(frames, ColumnId::GpuMemClockMhz),
        cpu_clock_avg_mhz: mean_present(frames, ColumnId::CpuMhz),
        cpu_clock_peak_mhz: peak_present(frames, ColumnId::CpuMhz),
        coverage,
    }
}

fn compute_aggregate_metrics(aggregate: &AggregateBenchmark) -> RunMetrics {
    let reported = MetricMethod::BuildwatchReported;
    RunMetrics {
        average_fps: Some(Tagged::new(aggregate.average_fps, reported)),
        fps_column_mean: None,
        one_percent_low_fps: Some(Tagged::new(aggregate.one_percent_low_fps, reported)),
        point_one_percent_low_fps: Some(Tagged::new(aggregate.point_one_percent_low_fps, reported)),
        frametime_p50_ms: Some(Tagged::new(aggregate.frametime_p50_ms, reported)),
        frametime_p95_ms: Some(Tagged::new(aggregate.frametime_p95_ms, reported)),
        frametime_p99_ms: Some(Tagged::new(aggregate.frametime_p99_ms, reported)),
        // BuildWatch has no per-frame data, so stutter, variance, frame rows and
        // duration are absent. Reported totalFrames is kept separate.
        stutter_count: None,
        frametime_variance_ms2: None,
        frame_count: None,
        reported_total_frames: Some(Tagged::new(aggregate.total_frames, reported)),
        duration_s: None,
        frames_over_1s: None,
        longest_stall_ms: aggregate
            .longest_ms
            .map(|value| Tagged::new(value, reported)),
        avg_cpu_load_pct: None,
        avg_gpu_load_pct: None,
        vram_peak_gib: aggregate
            .peak_vram_gib
            .map(|value| Tagged::new(value, reported)),
        ram_peak_gib: aggregate
            .peak_ram_gib
            .map(|value| Tagged::new(value, reported)),
        cpu_temp_peak_c: None,
        gpu_temp_peak_c: None,
        gpu_core_clock_avg_mhz: None,
        gpu_core_clock_peak_mhz: None,
        gpu_mem_clock_avg_mhz: None,
        gpu_mem_clock_peak_mhz: None,
        cpu_clock_avg_mhz: None,
        cpu_clock_peak_mhz: None,
        coverage: BTreeMap::new(),
    }
}

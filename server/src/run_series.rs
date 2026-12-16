//! Per-run frame-series downsampling and FPS histogram for `GET /api/runs/{id}/series`.

use serde_json::{Value, json};

use crate::series::{ColumnId, FrameLog};

pub const DEFAULT_POINTS: usize = 1200;
pub const MIN_POINTS: usize = 100;
pub const MAX_POINTS: usize = 5000;
pub const FPS_BIN_WIDTH: f64 = 5.0;

/// Full-series summary used to build the chart payload. All values here are
/// computed from the complete, decoded frame series, never from the
/// downsampled output.
pub fn build_series_payload(run_id: i64, parser: &str, frames: &FrameLog, points: usize) -> Value {
    let frametimes = frames
        .required_values(ColumnId::FrametimeMs)
        .unwrap_or_default();
    let fps_values = frames.required_values(ColumnId::Fps).unwrap_or_default();
    let n = frametimes.len();

    let elapsed = frames.column(ColumnId::ElapsedNs).and_then(|values| {
        values
            .iter()
            .copied()
            .collect::<Option<Vec<f64>>>()
            .filter(|values| values.len() == n && !values.is_empty())
    });
    let mut times = Vec::with_capacity(n);
    match elapsed {
        Some(elapsed) => {
            let origin = elapsed[0];
            for value in elapsed {
                times.push((value - origin) / 1_000_000_000.0);
            }
        }
        None => {
            let mut elapsed_ms = 0.0;
            for frametime in &frametimes {
                times.push(elapsed_ms / 1000.0);
                elapsed_ms += *frametime;
            }
        }
    }

    let bucket_count = (points / 2).max(1).min(n.max(1));
    let mut time_s = Vec::new();
    let mut frametime_ms = Vec::new();
    let mut bucket_time_s = Vec::with_capacity(bucket_count);
    let mut frametime_min = Vec::with_capacity(bucket_count);
    let mut frametime_max = Vec::with_capacity(bucket_count);

    if n > 0 {
        for bucket in 0..bucket_count {
            let start = bucket * n / bucket_count;
            let end = (bucket + 1) * n / bucket_count;
            if start >= end {
                continue;
            }
            let mut min_idx = start;
            let mut max_idx = start;
            for index in (start + 1)..end {
                if frametimes[index].total_cmp(&frametimes[min_idx]).is_lt() {
                    min_idx = index;
                }
                if frametimes[index].total_cmp(&frametimes[max_idx]).is_gt() {
                    max_idx = index;
                }
            }
            bucket_time_s.push(times[start]);
            frametime_min.push(frametimes[min_idx]);
            frametime_max.push(frametimes[max_idx]);
            if min_idx == max_idx {
                time_s.push(times[min_idx]);
                frametime_ms.push(frametimes[min_idx]);
            } else if min_idx < max_idx {
                time_s.push(times[min_idx]);
                frametime_ms.push(frametimes[min_idx]);
                time_s.push(times[max_idx]);
                frametime_ms.push(frametimes[max_idx]);
            } else {
                time_s.push(times[max_idx]);
                frametime_ms.push(frametimes[max_idx]);
                time_s.push(times[min_idx]);
                frametime_ms.push(frametimes[min_idx]);
            }
        }
    }

    let max_fps = fps_values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .fold(0.0_f64, f64::max);
    let bin_count = ((max_fps / FPS_BIN_WIDTH).ceil() as usize).max(1);
    let mut counts = vec![0u64; bin_count];
    for fps in &fps_values {
        if !fps.is_finite() || *fps < 0.0 {
            continue;
        }
        let index = ((*fps / FPS_BIN_WIDTH).floor() as usize).min(bin_count - 1);
        counts[index] += 1;
    }
    let bins: Vec<Value> = counts
        .iter()
        .enumerate()
        .map(|(index, count)| {
            let from = index as f64 * FPS_BIN_WIDTH;
            json!({
                "from_fps": from,
                "to_fps": from + FPS_BIN_WIDTH,
                "count": count,
            })
        })
        .collect();

    let frames_over_1s = frametimes.iter().filter(|value| **value > 1000.0).count() as u64;

    json!({
        "run_id": run_id,
        "has_series": true,
        "parser": parser,
        "source_frame_count": n,
        "requested_points": points,
        "bucket_count": frametime_min.len(),
        "time_s": time_s,
        "frametime_ms": frametime_ms,
        "bucket_time_s": bucket_time_s,
        "frametime_bucket_min_ms": frametime_min,
        "frametime_bucket_max_ms": frametime_max,
        "fps_histogram": {
            "bin_width_fps": FPS_BIN_WIDTH,
            "bins": bins,
        },
        "frames_over_1s": frames_over_1s,
    })
}

pub fn aggregate_series_payload(run_id: i64, parser: &str) -> Value {
    json!({
        "run_id": run_id,
        "has_series": false,
        "aggregate_only": true,
        "parser": parser,
        "message": "aggregate only, no per-frame data",
    })
}

//! Public method document used by the "How scoring works" page.
//!
//! Values are built from the same constants and field lists the scoring and
//! comparability engines use, so the published documentation cannot drift from
//! the implementation without a test failing.

use serde_json::{Value, json};

use crate::comparability::{BLOCKING_FIELDS, WARNING_FIELDS};
use crate::metrics::METRICS_VERSION;
use crate::model::MetricMethod;
use crate::parsers::mangohud_summary::{
    NOT_IMPLEMENTED_MESSAGE, PARSER_VERSION as SUMMARY_PARSER_VERSION,
};
use crate::scoring::{
    COMPONENT_ORDER, CONFIDENCE_HIGH_MIN_FRAMES, CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT,
    CONFIDENCE_MEDIUM_MIN_FRAMES, CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_1000_PLUS,
    CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_AGGREGATE,
    CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_FEWER_FRAMES, FIDELITY_POINTS_PER_STAR, LEAF_ORDER,
    NOMINAL_WEIGHT, PACING_RATIO_BEST, PACING_RATIO_WORST, SCORE_VERSION,
    STABILITY_ARTIFACT_DEDUCTION, STABILITY_CRASH_DEDUCTION, STABILITY_HANG_DEDUCTION,
    STUTTER_RATE_PER_1000_FOR_ZERO,
};

pub fn method_document() -> Value {
    let components: Vec<Value> = COMPONENT_ORDER
        .iter()
        .map(|component| {
            json!({
                "id": component.key(),
                "label": component.label(),
                "nominal_weight": component.nominal_weight(),
            })
        })
        .collect();

    let leaves: Vec<Value> = LEAF_ORDER
        .iter()
        .map(|leaf| {
            json!({
                "id": leaf,
                "component": leaf.component().key(),
                "label": leaf.label(),
                "nominal_weight": leaf.nominal_weight(),
            })
        })
        .collect();

    let method = |method: MetricMethod| json!({"key": method.key(), "label": method.label()});

    json!({
        "metrics_version": METRICS_VERSION,
        "score_version": SCORE_VERSION,
        "nominal_weight": NOMINAL_WEIGHT,
        "parsers": {
            "mangohud_frames": {"status": "implemented", "detection": "frame header containing fps and frametime"},
            "mangohud_summary": {
                "status": "not_implemented",
                "version": SUMMARY_PARSER_VERSION,
                "message": NOT_IMPLEMENTED_MESSAGE
            },
            "buildwatch": {"status": "implemented", "detection": "JSON object", "data_kind": "reported aggregates only; no per-frame series"}
        },
        "components": components,
        "leaves": leaves,
        "evidence": {
            "measured": {"key": method(MetricMethod::LogMeasured)["key"], "label": method(MetricMethod::LogMeasured)["label"]},
            "reported": {"key": method(MetricMethod::BuildwatchReported)["key"], "label": method(MetricMethod::BuildwatchReported)["label"]},
            "rated": {"key": "rated_by_me", "label": "rated by me"},
            "delta_rule": "A delta is never computed between values of different methods; values are shown side by side with a method_differs flag."
        },
        "metric_definitions": [
            {"id": "average_fps", "label": "Average FPS", "unit": "fps", "definition": "Throughput: frame count divided by elapsed duration. Duration is the elapsed timestamp span when every frame has an elapsed value and the span is positive; otherwise the sum of frametimes."},
            {"id": "fps_column_mean", "label": "FPS column arithmetic mean", "unit": "fps", "definition": "Secondary value: arithmetic mean of the log's fps column. It is not the primary average FPS."},
            {"id": "one_percent_low_fps", "label": "1% low", "unit": "fps", "definition": "Arithmetic mean of 1000/frametime over the slowest ceil(N * 1%) frames."},
            {"id": "point_one_percent_low_fps", "label": "0.1% low", "unit": "fps", "definition": "Arithmetic mean of 1000/frametime over the slowest ceil(N * 0.1%) frames."},
            {"id": "frametime_p50_ms", "label": "Frametime p50", "unit": "ms", "definition": "50th percentile of frametimes with linear interpolation (R-7)."},
            {"id": "frametime_p95_ms", "label": "Frametime p95", "unit": "ms", "definition": "95th percentile of frametimes with linear interpolation (R-7)."},
            {"id": "frametime_p99_ms", "label": "Frametime p99", "unit": "ms", "definition": "99th percentile of frametimes with linear interpolation (R-7)."},
            {"id": "stutter_count", "label": "Stutter count", "unit": "frames", "definition": "Count of frames whose frametime exceeds 2x the median of the previous up to 120 frames. Evaluated from the 31st frame (at least 30 prior frames); unavailable below 31 frames."},
            {"id": "frametime_variance_ms2", "label": "Frametime variance", "unit": "ms^2", "definition": "Population variance of frametimes."},
            {"id": "frame_count", "label": "Per-frame rows", "unit": "frames", "definition": "Number of per-frame rows in a per-frame log. Never populated from BuildWatch totalFrames."},
            {"id": "reported_total_frames", "label": "Reported total frames", "unit": "frames", "definition": "BuildWatch meta/frameTime totalFrames, tagged BuildWatch-reported."},
            {"id": "duration_s", "label": "Run duration", "unit": "s", "definition": "Elapsed timestamp span, or summed frametimes when elapsed is incomplete. Not extracted from BuildWatch prose."},
            {"id": "frames_over_1s", "label": "Frames over 1 s", "unit": "frames", "definition": "Count of frames with frametime strictly greater than 1000 ms. Display only; not used by the stability score."},
            {"id": "longest_stall_ms", "label": "Longest stall", "unit": "ms", "definition": "Maximum frametime measured from the log. For BuildWatch, longestMs tagged BuildWatch-reported. Display only; not used by the stability score."},
            {"id": "avg_cpu_load_pct", "label": "Average CPU load", "unit": "%", "definition": "Mean of non-missing log values."},
            {"id": "avg_gpu_load_pct", "label": "Average GPU load", "unit": "%", "definition": "Mean of non-missing log values."},
            {"id": "vram_peak_gib", "label": "VRAM peak", "unit": "GiB", "definition": "Maximum gpu_vram_used log value, or BuildWatch peakVramGb tagged reported."},
            {"id": "ram_peak_gib", "label": "RAM peak", "unit": "GiB", "definition": "Maximum ram_used log value, or BuildWatch peakRamGb tagged reported."},
            {"id": "cpu_temp_peak_c", "label": "CPU temperature peak", "unit": "degC", "definition": "Maximum non-missing log value; unavailable if the column is absent."},
            {"id": "gpu_temp_peak_c", "label": "GPU temperature peak", "unit": "degC", "definition": "Maximum non-missing log value; unavailable if the column is absent."},
            {"id": "gpu_core_clock_avg_mhz", "label": "GPU core clock (mean)", "unit": "MHz", "definition": "Mean of non-missing gpu_core_clock values when the column is present."},
            {"id": "gpu_core_clock_peak_mhz", "label": "GPU core clock (peak)", "unit": "MHz", "definition": "Maximum non-missing gpu_core_clock value when the column is present."},
            {"id": "gpu_mem_clock_avg_mhz", "label": "GPU memory clock (mean)", "unit": "MHz", "definition": "Mean of non-missing gpu_mem_clock values when the column is present."},
            {"id": "gpu_mem_clock_peak_mhz", "label": "GPU memory clock (peak)", "unit": "MHz", "definition": "Maximum non-missing gpu_mem_clock value when the column is present."},
            {"id": "cpu_clock_avg_mhz", "label": "CPU clock (mean)", "unit": "MHz", "definition": "Mean of non-missing cpu_mhz values when the column is present."},
            {"id": "cpu_clock_peak_mhz", "label": "CPU clock (peak)", "unit": "MHz", "definition": "Maximum non-missing cpu_mhz value when the column is present."}
        ],
        "scoring": {
            "composite": "sum(score_i * nominal_weight_i) / sum(nominal_weight_i) over present leaves; missing leaves are omitted and remaining weights renormalised",
            "renormalisation": "Absent leaves are left out rather than estimated. Present leaves receive an effective weight and contribution that sum to the composite.",
            "performance": {
                "leaf_formula": "100 * min(value / target_fps, 1)",
                "target_required": true,
                "note": "Leaves without a target FPS are omitted. Values from BuildWatch are scored as BuildWatch-reported."
            },
            "frame_pacing": {
                "tail_formula": "100 * clamp((ratio_worst - p99/p50) / (ratio_worst - ratio_best), 0, 1)",
                "ratio_best": PACING_RATIO_BEST,
                "ratio_worst": PACING_RATIO_WORST,
                "stutter_formula": "100 * clamp(1 - (1000 * stutters / frame_count) / stutter_rate_for_zero, 0, 1)",
                "stutter_rate_for_zero_per_1000_frames": STUTTER_RATE_PER_1000_FOR_ZERO,
                "note": "Tail and stutter leaf methods must each be internally consistent; no score is computed by mixing methods."
            },
            "stability": {
                "formula": "clamp(100 - crash_deduction*crashes - hang_deduction*hangs - artifact_deduction*artifact_events, 0, 100)",
                "crash_deduction": STABILITY_CRASH_DEDUCTION,
                "hang_deduction": STABILITY_HANG_DEDUCTION,
                "artifact_deduction": STABILITY_ARTIFACT_DEDUCTION,
                "note": "Rated by the tester. All three counts must be recorded; an unrated run omits this leaf. Frames over 1 s and longest stall do not feed this score."
            },
            "graphics_fidelity": {
                "formula": "fidelity_points_per_star * rating",
                "rating_scale": "1-5 (integers)",
                "fidelity_points_per_star": FIDELITY_POINTS_PER_STAR,
                "note": "Rated by the tester; omitted when unrated."
            }
        },
        "confidence": {
            "present_weight_counts_measured_reported_and_rated": true,
            "measured_only_share_reported_separately": true,
            "high": {
                "min_per_frame_rows": CONFIDENCE_HIGH_MIN_FRAMES,
                "min_present_weight": CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT
            },
            "medium": {
                "per_frame_log": {
                    "min_per_frame_rows": CONFIDENCE_MEDIUM_MIN_FRAMES,
                    "min_present_weight_with_at_least_1000_rows": CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_1000_PLUS,
                    "min_present_weight_with_100_to_999_rows": CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_FEWER_FRAMES
                },
                "aggregate_only_log": {
                    "min_present_weight": CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_AGGREGATE
                }
            },
            "low": "everything else; reasons are always listed",
            "buildwatch_note": "BuildWatch logs have no per-frame rows, so they reach at most Medium confidence (only with at least 90 weight points present)."
        },
        "comparability": {
            "blocking": {
                "rule": "must match and be non-missing; missing values are unknown, not equal",
                "fields": BLOCKING_FIELDS.iter().map(|field| json!({"id": field, "label": field.label()})).collect::<Vec<_>>()
            },
            "warning_only": {
                "rule": "flagged differences do not block a winner",
                "fields": WARNING_FIELDS.iter().map(|field| json!({"id": field, "label": field.label()})).collect::<Vec<_>>()
            },
            "normalisation": "strings are trimmed, whitespace-collapsed and compared case-insensitively; resolution compares width and height; target FPS compares numerically"
        },
        "verified_build": {
            "definition": "A build is verified when it has a High-confidence per-frame run with all blocking comparability fields filled. Representative-run order: highest confidence tier, then highest composite score, then newest."
        },
        "backup": "Backups are consistent single-file SQLite snapshots (VACUUM INTO), never a raw copy of a live WAL database."
    })
}

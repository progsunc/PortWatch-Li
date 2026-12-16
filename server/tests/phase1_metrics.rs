mod common;

use common::{
    assert_tagged_f64, assert_tagged_u64, parse_buildwatch_sample, parse_mangohud_sample,
    parse_victory_frame_log,
};
use portwatch_server::metrics::{MetricCoverage, compute_metrics, count_stutters};
use portwatch_server::model::MetricMethod;
use portwatch_server::model::MetricMethod::{BuildwatchReported, LogMeasured};

#[test]
fn mangohud_sample_metrics_match_independent_reference_values() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let m = LogMeasured;

    // Average FPS is throughput (frames / elapsed span) = 27.36958...
    // The arithmetic mean of the fps column is stored separately = 32.74198...
    assert_tagged_f64(
        "average_fps",
        &metrics.average_fps,
        27.369_580_886_846_162,
        m,
    );
    assert_tagged_f64(
        "fps_column_mean",
        &metrics.fps_column_mean,
        32.741_984_579_796_92,
        m,
    );
    assert_tagged_f64(
        "one_percent_low_fps",
        &metrics.one_percent_low_fps,
        10.689_596_143_841_172,
        m,
    );
    assert_tagged_f64(
        "point_one_percent_low_fps",
        &metrics.point_one_percent_low_fps,
        0.854_165_593_052_405_1,
        m,
    );
    assert_tagged_f64("frametime_p50_ms", &metrics.frametime_p50_ms, 31.028, m);
    assert_tagged_f64(
        "frametime_p95_ms",
        &metrics.frametime_p95_ms,
        46.238_019_999_999_99,
        m,
    );
    assert_tagged_f64(
        "frametime_p99_ms",
        &metrics.frametime_p99_ms,
        64.644_719_999_999_99,
        m,
    );
    assert_tagged_u64("stutter_count", &metrics.stutter_count, 194, m);
    assert_tagged_f64(
        "frametime_variance_ms2",
        &metrics.frametime_variance_ms2,
        28_687.513_220_929_62,
        m,
    );
    assert_tagged_u64("frame_count", &metrics.frame_count, 17_235, m);
    assert!(metrics.reported_total_frames.is_none());
    assert_tagged_f64("duration_s", &metrics.duration_s, 629.713_698_257, m);
    assert_tagged_u64("frames_over_1s", &metrics.frames_over_1s, 11, m);
    assert_tagged_f64("longest_stall_ms", &metrics.longest_stall_ms, 12_044.4, m);
}

#[test]
fn mangohud_sample_optional_metrics_and_coverage_are_complete() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let m = LogMeasured;

    assert_tagged_f64(
        "avg_cpu_load_pct",
        &metrics.avg_cpu_load_pct,
        73.946_072_357_992_46,
        m,
    );
    assert_tagged_f64(
        "avg_gpu_load_pct",
        &metrics.avg_gpu_load_pct,
        82.944_879_605_454_02,
        m,
    );
    assert_tagged_f64("vram_peak_gib", &metrics.vram_peak_gib, 10.3219, m);
    assert_tagged_f64("ram_peak_gib", &metrics.ram_peak_gib, 13.6282, m);
    assert_tagged_f64("cpu_temp_peak_c", &metrics.cpu_temp_peak_c, 78.0, m);
    assert_tagged_f64("gpu_temp_peak_c", &metrics.gpu_temp_peak_c, 64.0, m);
    assert_tagged_f64(
        "gpu_core_clock_avg_mhz",
        &metrics.gpu_core_clock_avg_mhz,
        2_267.304_496_663_766,
        m,
    );
    assert_tagged_f64(
        "gpu_core_clock_peak_mhz",
        &metrics.gpu_core_clock_peak_mhz,
        2_606.0,
        m,
    );
    assert_tagged_f64(
        "gpu_mem_clock_avg_mhz",
        &metrics.gpu_mem_clock_avg_mhz,
        1_000.0,
        m,
    );
    assert_tagged_f64(
        "gpu_mem_clock_peak_mhz",
        &metrics.gpu_mem_clock_peak_mhz,
        1_000.0,
        m,
    );
    assert_tagged_f64(
        "cpu_clock_avg_mhz",
        &metrics.cpu_clock_avg_mhz,
        4_617.928_343_487_09,
        m,
    );
    assert_tagged_f64(
        "cpu_clock_peak_mhz",
        &metrics.cpu_clock_peak_mhz,
        4_683.0,
        m,
    );

    assert_eq!(metrics.coverage.len(), 16);
    for (column, coverage) in &metrics.coverage {
        assert_eq!(
            coverage,
            &MetricCoverage {
                present: 17_235,
                total: 17_235
            },
            "unexpected coverage for {column}"
        );
    }
}

#[test]
fn victory_frame_log_metrics_match_independent_reference_values() {
    let parsed = parse_victory_frame_log();
    let metrics = compute_metrics(&parsed);
    let m = LogMeasured;

    assert_tagged_f64(
        "average_fps",
        &metrics.average_fps,
        20.951_028_170_769_277,
        m,
    );
    assert_tagged_f64(
        "fps_column_mean",
        &metrics.fps_column_mean,
        22.120_866_295_624_847,
        m,
    );
    assert_tagged_f64(
        "one_percent_low_fps",
        &metrics.one_percent_low_fps,
        9.060_801_953_463_333,
        m,
    );
    assert_tagged_f64(
        "point_one_percent_low_fps",
        &metrics.point_one_percent_low_fps,
        2.320_760_119_673_517,
        m,
    );
    assert_tagged_f64("frametime_p50_ms", &metrics.frametime_p50_ms, 44.66245, m);
    assert_tagged_f64(
        "frametime_p95_ms",
        &metrics.frametime_p95_ms,
        68.240_599_999_999_99,
        m,
    );
    assert_tagged_f64("frametime_p99_ms", &metrics.frametime_p99_ms, 85.229_854, m);
    assert_tagged_u64("stutter_count", &metrics.stutter_count, 84, m);
    assert_tagged_f64(
        "frametime_variance_ms2",
        &metrics.frametime_variance_ms2,
        399.065_967_395_516_74,
        m,
    );
    assert_tagged_u64("frame_count", &metrics.frame_count, 24_822, m);
    assert!(metrics.reported_total_frames.is_none());
    assert_tagged_f64("duration_s", &metrics.duration_s, 1_184.762_857_349, m);
    assert_tagged_u64("frames_over_1s", &metrics.frames_over_1s, 2, m);
    assert_tagged_f64("longest_stall_ms", &metrics.longest_stall_ms, 1_056.88, m);

    assert_tagged_f64(
        "avg_cpu_load_pct",
        &metrics.avg_cpu_load_pct,
        39.819_029_776_005_16,
        m,
    );
    assert_tagged_f64(
        "avg_gpu_load_pct",
        &metrics.avg_gpu_load_pct,
        96.877_245_991_459_19,
        m,
    );
    assert_tagged_f64("vram_peak_gib", &metrics.vram_peak_gib, 11.9043, m);
    assert_tagged_f64("ram_peak_gib", &metrics.ram_peak_gib, 21.2429, m);
    assert_tagged_f64("cpu_temp_peak_c", &metrics.cpu_temp_peak_c, 65.0, m);
    assert_tagged_f64("gpu_temp_peak_c", &metrics.gpu_temp_peak_c, 65.0, m);
    assert_tagged_f64(
        "gpu_core_clock_avg_mhz",
        &metrics.gpu_core_clock_avg_mhz,
        2_541.588_429_618_886_5,
        m,
    );
    assert_tagged_f64(
        "gpu_core_clock_peak_mhz",
        &metrics.gpu_core_clock_peak_mhz,
        2_644.0,
        m,
    );
    assert_tagged_f64(
        "cpu_clock_avg_mhz",
        &metrics.cpu_clock_avg_mhz,
        4_616.627_870_437_515,
        m,
    );
    assert_tagged_f64(
        "cpu_clock_peak_mhz",
        &metrics.cpu_clock_peak_mhz,
        4_853.0,
        m,
    );
    assert_eq!(metrics.coverage.len(), 16);
    assert!(
        metrics
            .coverage
            .values()
            .all(|coverage| coverage.present == 24_822 && coverage.total == 24_822)
    );
}

#[test]
fn buildwatch_metrics_are_reported_never_log_measured() {
    let parsed = parse_buildwatch_sample();
    let metrics = compute_metrics(&parsed);
    let r = BuildwatchReported;

    assert_tagged_f64("average_fps", &metrics.average_fps, 32.9, r);
    assert!(metrics.fps_column_mean.is_none());
    assert_tagged_f64("one_percent_low_fps", &metrics.one_percent_low_fps, 19.1, r);
    assert_tagged_f64(
        "point_one_percent_low_fps",
        &metrics.point_one_percent_low_fps,
        13.3,
        r,
    );
    assert_tagged_f64("frametime_p50_ms", &metrics.frametime_p50_ms, 29.7, r);
    assert_tagged_f64("frametime_p95_ms", &metrics.frametime_p95_ms, 42.4, r);
    assert_tagged_f64("frametime_p99_ms", &metrics.frametime_p99_ms, 52.4, r);
    assert_tagged_f64("longest_stall_ms", &metrics.longest_stall_ms, 164.1, r);

    // No per-frame data: these stay missing rather than being inferred.
    assert!(metrics.stutter_count.is_none());
    assert!(metrics.frametime_variance_ms2.is_none());
    assert!(metrics.frame_count.is_none());
    assert!(metrics.duration_s.is_none());
    assert!(metrics.frames_over_1s.is_none());
    assert!(metrics.avg_cpu_load_pct.is_none());
    assert!(metrics.avg_gpu_load_pct.is_none());
    assert!(metrics.cpu_temp_peak_c.is_none());
    assert!(metrics.gpu_temp_peak_c.is_none());
    assert!(metrics.gpu_core_clock_avg_mhz.is_none());
    assert!(metrics.gpu_core_clock_peak_mhz.is_none());
    assert!(metrics.gpu_mem_clock_avg_mhz.is_none());
    assert!(metrics.gpu_mem_clock_peak_mhz.is_none());
    assert!(metrics.cpu_clock_avg_mhz.is_none());
    assert!(metrics.cpu_clock_peak_mhz.is_none());

    // Reported totalFrames is kept separately and never becomes frame_count.
    assert_eq!(metrics.frame_count, None);
    assert_tagged_u64(
        "reported_total_frames",
        &metrics.reported_total_frames,
        18_744,
        r,
    );
    assert_tagged_f64("vram_peak_gib", &metrics.vram_peak_gib, 11.1, r);
    assert_tagged_f64("ram_peak_gib", &metrics.ram_peak_gib, 4.5, r);
    assert!(metrics.coverage.is_empty());

    // Every populated numeric field is tagged BuildWatch-reported.
    let tagged_methods: Vec<MetricMethod> = [
        metrics.average_fps.as_ref().unwrap().method,
        metrics.one_percent_low_fps.as_ref().unwrap().method,
        metrics.point_one_percent_low_fps.as_ref().unwrap().method,
        metrics.frametime_p50_ms.as_ref().unwrap().method,
        metrics.frametime_p95_ms.as_ref().unwrap().method,
        metrics.frametime_p99_ms.as_ref().unwrap().method,
        metrics.longest_stall_ms.as_ref().unwrap().method,
        metrics.reported_total_frames.as_ref().unwrap().method,
        metrics.vram_peak_gib.as_ref().unwrap().method,
        metrics.ram_peak_gib.as_ref().unwrap().method,
    ]
    .into_iter()
    .collect();
    assert!(tagged_methods.contains(&BuildwatchReported));
    assert!(
        tagged_methods
            .iter()
            .all(|method| *method == BuildwatchReported)
    );
}

#[test]
fn stutter_count_requires_thirty_prior_frames_and_uses_a_120_frame_window() {
    assert_eq!(count_stutters(&[16.0; 30]), None);
    assert_eq!(count_stutters(&[16.0; 31]), Some(0));

    let mut frames = vec![16.0; 30];
    frames.push(100.0); // 30 prior frames; 100 > 2 * 16
    assert_eq!(count_stutters(&frames), Some(1));

    // A sustained slowdown adapts the trailing median: after 120 slow frames the
    // old 16 ms baseline has left the window.
    let mut frames = vec![16.0; 130];
    frames.push(40.0);
    frames.extend(std::iter::repeat_n(40.0, 119));
    let stutters = count_stutters(&frames).unwrap();
    // First 40 ms frame is a stutter; the next 119 use windows that still
    // contain enough 16 ms frames for the median to stay below 20 ms for a
    // while, then adapt. Just assert it is finite and far below "every frame".
    assert!(stutters > 0 && stutters < 120, "stutters={stutters}");
    let last = count_stutters(&[40.0; 130]).unwrap();
    assert_eq!(last, 0, "constant frametime has no stutters");
}

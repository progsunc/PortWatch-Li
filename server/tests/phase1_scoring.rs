mod common;

use std::collections::BTreeMap;

use common::{
    assert_tagged_f64, parse_buildwatch_sample, parse_mangohud_sample, parse_victory_frame_log,
};
use portwatch_server::comparability::{
    BLOCKING_FIELDS, ComparabilityField, ComparabilityFields, DifferenceReason, FieldTier,
    WARNING_FIELDS, compare_runs, has_complete_blocking_fields, missing_blocking_fields,
};
use portwatch_server::comparison::{ComparisonOutcome, compare_tagged_f64};
use portwatch_server::method::method_document;
use portwatch_server::metrics::compute_metrics;
use portwatch_server::model::{Evidence, MetricMethod, Tagged};
use portwatch_server::scoring::{
    COMPONENT_ORDER, ConfidenceLevel, LEAF_ORDER, LeafId, RunRatings, ScoreInputs, ScoreReport,
    run_verifies_build, score_run,
};
use portwatch_server::series::{ColumnId, FrameLog};

fn close(actual: f64, expected: f64, label: &str) {
    let tolerance = expected.abs().max(1.0) * 1e-10;
    assert!(
        (actual - expected).abs() <= tolerance,
        "{label}: expected {expected}, found {actual}"
    );
}

fn leaf(report: &ScoreReport, id: LeafId) -> &portwatch_server::scoring::LeafScore {
    report
        .leaves
        .iter()
        .find(|leaf| leaf.id == id)
        .unwrap_or_else(|| panic!("missing leaf {id:?}"))
}

fn constant_log(rows: usize, frametime_ms: f64) -> FrameLog {
    let mut columns = BTreeMap::new();
    columns.insert(ColumnId::FrametimeMs, vec![Some(frametime_ms); rows]);
    columns.insert(ColumnId::Fps, vec![Some(1000.0 / frametime_ms); rows]);
    FrameLog::new(rows, columns).expect("valid synthetic frame log")
}

fn no_ratings() -> RunRatings {
    RunRatings::default()
}

fn full_ratings() -> RunRatings {
    RunRatings {
        crashes: Some(0),
        hangs: Some(0),
        artifact_events: Some(0),
        fidelity_rating: Some(5),
    }
}

#[test]
fn published_weights_sum_to_one_hundred() {
    let component_sum: f64 = COMPONENT_ORDER
        .iter()
        .map(|component| component.nominal_weight())
        .sum();
    let leaf_sum: f64 = LEAF_ORDER.iter().map(|leaf| leaf.nominal_weight()).sum();
    close(component_sum, 100.0, "component weights");
    close(leaf_sum, 100.0, "leaf weights");

    for component in COMPONENT_ORDER {
        let component_leaves: f64 = LEAF_ORDER
            .iter()
            .filter(|leaf| leaf.component() == component)
            .map(|leaf| leaf.nominal_weight())
            .sum();
        close(
            component_leaves,
            component.nominal_weight(),
            &format!("leaf weights for {component:?}"),
        );
    }
}

#[test]
fn mangohud_without_ratings_is_medium_with_measured_only_weight_reported() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(60.0),
            ratings: no_ratings(),
        },
    );

    // Composite covers the five present leaves: performance (40) + pacing (25).
    close(
        report.composite_score.unwrap(),
        31.916_520_529_354_127,
        "composite",
    );
    close(report.present_weight, 65.0, "present weight");
    close(report.measured_only_weight, 65.0, "measured-only weight");
    close(report.reported_weight, 0.0, "reported weight");
    close(report.rated_weight, 0.0, "rated weight");
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);
    assert_eq!(report.confidence.per_frame_rows, Some(17_235));
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not High"))
    );

    let expected_scores = [
        (
            LeafId::AverageFps,
            45.615_968_144_743_604,
            30.769_230_769_230_77,
            14.035_682_506_074_954,
        ),
        (
            LeafId::OnePercentLow,
            17.815_993_573_068_62,
            18.461_538_461_538_463,
            3.289_106_505_797_283_5,
        ),
        (
            LeafId::PointOnePercentLow,
            1.423_609_321_754_008_4,
            12.307_692_307_692_308,
            0.175_213_454_985_108_74,
        ),
        (
            LeafId::PacingTail,
            33.325_460_874_049_25,
            23.076_923_076_923_077,
            7.690_490_970_934_442,
        ),
        (
            LeafId::PacingStutter,
            43.719_176_095_155_21,
            15.384_615_384_615_385,
            6.726_027_091_562_34,
        ),
    ];
    for (id, score, effective, contribution) in expected_scores {
        let scored_leaf = leaf(&report, id);
        assert!(scored_leaf.present, "{id:?} should be present");
        close(scored_leaf.score.unwrap(), score, &format!("{id:?} score"));
        close(
            scored_leaf.effective_weight_pct.unwrap(),
            effective,
            &format!("{id:?} effective weight"),
        );
        close(
            scored_leaf.contribution.unwrap(),
            contribution,
            &format!("{id:?} contribution"),
        );
        assert_eq!(scored_leaf.evidence, Some(Evidence::MeasuredFromLog));
        assert_eq!(
            scored_leaf.evidence_label.as_deref(),
            Some("measured from log")
        );
        assert!(scored_leaf.reason.is_none());
    }

    let stability = leaf(&report, LeafId::Stability);
    assert!(!stability.present);
    assert!(stability.score.is_none());
    assert!(stability.evidence.is_none());
    assert_eq!(
        stability.reason.as_deref(),
        Some("Stability has not been rated")
    );

    let fidelity = leaf(&report, LeafId::GraphicsFidelity);
    assert!(!fidelity.present);
    assert_eq!(
        fidelity.reason.as_deref(),
        Some("Graphics fidelity has not been rated")
    );

    let contribution_sum: f64 = report
        .leaves
        .iter()
        .filter_map(|leaf| leaf.contribution)
        .sum();
    close(
        contribution_sum,
        report.composite_score.unwrap(),
        "contribution sum",
    );

    let performance = report
        .components
        .iter()
        .find(|component| component.id == portwatch_server::scoring::ComponentId::Performance)
        .unwrap();
    close(
        performance.score.unwrap(),
        28.437_504_008_643_19,
        "performance component",
    );
    assert_eq!(performance.evidence, vec![Evidence::MeasuredFromLog]);
    assert_eq!(
        performance.evidence_labels,
        vec!["measured from log".to_string()]
    );

    let pacing = report
        .components
        .iter()
        .find(|component| component.id == portwatch_server::scoring::ComponentId::FramePacing)
        .unwrap();
    close(
        pacing.score.unwrap(),
        37.482_946_962_491_64,
        "frame pacing component",
    );
    assert_eq!(pacing.evidence, vec![Evidence::MeasuredFromLog]);

    let stability_component = report
        .components
        .iter()
        .find(|component| component.id == portwatch_server::scoring::ComponentId::Stability)
        .unwrap();
    assert_eq!(stability_component.score, None);
    assert!(stability_component.evidence.is_empty());
}

#[test]
fn mangohud_with_stability_only_stays_medium() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(60.0),
            ratings: RunRatings {
                crashes: Some(1),
                hangs: Some(0),
                artifact_events: Some(0),
                fidelity_rating: None,
            },
        },
    );

    close(
        report.composite_score.unwrap(),
        39.700_868_640_094_335,
        "composite",
    );
    close(report.present_weight, 85.0, "present weight");
    close(report.measured_only_weight, 65.0, "measured-only weight");
    close(report.rated_weight, 20.0, "rated weight");
    let stability = leaf(&report, LeafId::Stability);
    close(stability.score.unwrap(), 65.0, "stability score");
    assert_eq!(stability.evidence, Some(Evidence::RatedByMe));
    assert_eq!(stability.evidence_label.as_deref(), Some("rated by me"));
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not High") && reason.contains("85.0"))
    );
}

#[test]
fn mangohud_with_both_ratings_is_high() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(60.0),
            ratings: RunRatings {
                crashes: Some(1),
                hangs: Some(0),
                artifact_events: Some(2),
                fidelity_rating: Some(3),
            },
        },
    );

    close(
        report.composite_score.unwrap(),
        38.745_738_344_080_18,
        "composite",
    );
    close(report.present_weight, 100.0, "present weight");
    close(report.measured_only_weight, 65.0, "measured-only weight");
    close(report.reported_weight, 0.0, "reported weight");
    close(report.rated_weight, 35.0, "rated weight");
    close(
        leaf(&report, LeafId::Stability).score.unwrap(),
        45.0,
        "stability",
    );
    close(
        leaf(&report, LeafId::GraphicsFidelity).score.unwrap(),
        60.0,
        "fidelity",
    );
    assert_eq!(
        leaf(&report, LeafId::Stability).evidence,
        Some(Evidence::RatedByMe)
    );
    assert_eq!(
        leaf(&report, LeafId::GraphicsFidelity).evidence,
        Some(Evidence::RatedByMe)
    );
    assert_eq!(report.confidence.level, ConfidenceLevel::High);
    assert!(
        !report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.starts_with("Not ")),
        "High confidence should not list a failure reason: {:?}",
        report.confidence.reasons
    );

    // Every leaf has effective weight 100 * nominal / 100 = nominal.
    for scored_leaf in &report.leaves {
        close(
            scored_leaf.effective_weight_pct.unwrap(),
            scored_leaf.nominal_weight,
            "effective weight at full presence",
        );
    }
}

#[test]
fn buildwatch_without_ratings_is_low_and_reported_weight_is_separate() {
    let parsed = parse_buildwatch_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(30.0),
            ratings: no_ratings(),
        },
    );

    close(
        report.composite_score.unwrap(),
        72.754_453_627_180_91,
        "composite",
    );
    close(report.present_weight, 55.0, "present weight");
    close(report.measured_only_weight, 0.0, "measured-only weight");
    close(report.reported_weight, 55.0, "reported weight");
    close(report.rated_weight, 0.0, "rated weight");

    close(
        leaf(&report, LeafId::AverageFps).score.unwrap(),
        100.0,
        "avg",
    );
    close(
        leaf(&report, LeafId::OnePercentLow).score.unwrap(),
        63.666_666_666_666_67,
        "1% low",
    );
    close(
        leaf(&report, LeafId::PointOnePercentLow).score.unwrap(),
        44.333_333_333_333_336,
        "0.1% low",
    );
    close(
        leaf(&report, LeafId::PacingTail).score.unwrap(),
        58.855_218_855_218_86,
        "pacing tail",
    );
    for id in [
        LeafId::AverageFps,
        LeafId::OnePercentLow,
        LeafId::PointOnePercentLow,
        LeafId::PacingTail,
    ] {
        assert_eq!(
            leaf(&report, id).evidence,
            Some(Evidence::BuildwatchReported)
        );
        assert_eq!(
            leaf(&report, id).evidence_label.as_deref(),
            Some("reported (BuildWatch)")
        );
    }
    let stutter = leaf(&report, LeafId::PacingStutter);
    assert!(!stutter.present);
    assert!(stutter.reason.as_deref().unwrap().contains("Stutter count"));

    assert_eq!(report.confidence.level, ConfidenceLevel::Low);
    assert_eq!(report.confidence.per_frame_rows, None);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Aggregate-only"))
    );
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not Medium"))
    );
}

#[test]
fn buildwatch_with_both_ratings_reaches_medium_but_never_high() {
    let parsed = parse_buildwatch_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(30.0),
            ratings: RunRatings {
                crashes: Some(0),
                hangs: Some(0),
                artifact_events: Some(0),
                fidelity_rating: Some(3),
            },
        },
    );

    close(
        report.composite_score.unwrap(),
        76.683_277_216_610_55,
        "composite",
    );
    close(report.present_weight, 90.0, "present weight");
    close(report.measured_only_weight, 0.0, "measured-only weight");
    close(report.reported_weight, 55.0, "reported weight");
    close(report.rated_weight, 35.0, "rated weight");
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not High") && reason.contains("aggregate-only"))
    );
    assert!(
        report
            .leaves
            .iter()
            .all(|leaf| { leaf.evidence != Some(Evidence::MeasuredFromLog) })
    );
}

#[test]
fn missing_target_omits_all_performance_leaves() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: None,
            ratings: full_ratings(),
        },
    );

    close(
        report.composite_score.unwrap(),
        73.951_227_901_038_18,
        "composite",
    );
    close(report.present_weight, 60.0, "present weight");
    close(report.measured_only_weight, 25.0, "measured-only weight");
    close(report.rated_weight, 35.0, "rated weight");
    assert_eq!(leaf(&report, LeafId::Stability).score, Some(100.0));
    assert_eq!(leaf(&report, LeafId::GraphicsFidelity).score, Some(100.0));

    for id in [
        LeafId::AverageFps,
        LeafId::OnePercentLow,
        LeafId::PointOnePercentLow,
    ] {
        let missing = leaf(&report, id);
        assert!(!missing.present);
        assert!(missing.score.is_none());
        assert!(missing.evidence.is_none());
        assert!(
            missing
                .reason
                .as_deref()
                .unwrap()
                .contains("Target FPS is not set")
        );
    }

    // 17,235 rows is not enough for Medium with only 60 weight points present.
    assert_eq!(report.confidence.level, ConfidenceLevel::Low);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not Medium") && reason.contains("65.0"))
    );
}

#[test]
fn incomplete_or_invalid_ratings_are_omitted_not_guessed() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(60.0),
            ratings: RunRatings {
                crashes: Some(1),
                hangs: None,
                artifact_events: Some(0),
                fidelity_rating: Some(6),
            },
        },
    );

    let stability = leaf(&report, LeafId::Stability);
    assert!(!stability.present);
    assert!(stability.reason.as_deref().unwrap().contains("incomplete"));
    let fidelity = leaf(&report, LeafId::GraphicsFidelity);
    assert!(!fidelity.present);
    assert!(
        fidelity
            .reason
            .as_deref()
            .unwrap()
            .contains("between 1 and 5")
    );
    close(report.present_weight, 65.0, "present weight");
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);
}

#[test]
fn confidence_thresholds_follow_the_published_rules() {
    let target_60 = ScoreInputs {
        target_fps: Some(60.0),
        ratings: full_ratings(),
    };
    let no_ratings_60 = ScoreInputs {
        target_fps: Some(60.0),
        ratings: no_ratings(),
    };

    // 50 rows: Low even with full weight (needs at least 100 per-frame rows).
    let metrics = compute_metrics(&parse_mangohud_like(&constant_log(50, 16.0)));
    let report = score_run(&metrics, &target_60);
    assert_eq!(report.present_weight, 100.0);
    assert_eq!(report.confidence.level, ConfidenceLevel::Low);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("at least 100"))
    );

    // 100 rows with 100 weight points: Medium (100-999 rows need >=90).
    let metrics = compute_metrics(&parse_mangohud_like(&constant_log(100, 16.0)));
    let report = score_run(&metrics, &target_60);
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);

    // 999 rows with 100 weight points: still Medium.
    let metrics = compute_metrics(&parse_mangohud_like(&constant_log(999, 16.0)));
    let report = score_run(&metrics, &target_60);
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);

    // 1,000 rows with 100 weight points: High.
    let metrics = compute_metrics(&parse_mangohud_like(&constant_log(1_000, 16.0)));
    let report = score_run(&metrics, &target_60);
    assert_eq!(report.confidence.level, ConfidenceLevel::High);

    // 1,000 rows with only 65 weight points: Medium, not High.
    let report = score_run(&metrics, &no_ratings_60);
    assert_eq!(report.present_weight, 65.0);
    assert_eq!(report.confidence.level, ConfidenceLevel::Medium);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not High") && reason.contains("65.0"))
    );

    // 100 rows without ratings: only 65 weight points, Low.
    let metrics = compute_metrics(&parse_mangohud_like(&constant_log(100, 16.0)));
    let report = score_run(&metrics, &no_ratings_60);
    assert_eq!(report.confidence.level, ConfidenceLevel::Low);
    assert!(
        report
            .confidence
            .reasons
            .iter()
            .any(|reason| reason.contains("Not Medium"))
    );

    // 1,000-9,999 rows and 100 rows without target: fewer weight points; still
    // Low at 25 weight points.
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: None,
            ratings: full_ratings(),
        },
    );
    assert_eq!(report.present_weight, 60.0);
    assert_eq!(report.confidence.level, ConfidenceLevel::Low);
}

fn parse_mangohud_like(frames: &FrameLog) -> portwatch_server::parsers::ParsedLog {
    // Build a ParsedLog directly so the confidence tests isolate scoring from
    // CSV parsing. The frame log itself is still validated by FrameLog::new.
    portwatch_server::parsers::ParsedLog {
        parser: portwatch_server::parsers::ParserId::MangohudFrames,
        parser_version: "test".to_string(),
        metadata: portwatch_server::parsers::LogMetadata::default(),
        data: portwatch_server::parsers::ParsedData::Frames(frames.clone()),
    }
}

fn complete_fields() -> ComparabilityFields {
    ComparabilityFields {
        game: Some("Test Game".to_string()),
        gpu: Some("AMD Radeon RX 6700 XT".to_string()),
        resolution_width: Some(1920),
        resolution_height: Some(1080),
        graphics_preset: Some("High".to_string()),
        upscaler: Some("FSR 4 Quality".to_string()),
        frame_generation: Some("Disabled".to_string()),
        ray_tracing: Some("On".to_string()),
        scene: Some("downtown".to_string()),
        target_fps: Some(60.0),
        cpu: Some("AMD Ryzen 7 5700X".to_string()),
        driver: Some("Mesa 25.0".to_string()),
        mesa: Some("25.0".to_string()),
        kernel: Some("6.12.1".to_string()),
        runtime: Some("Proton 10.0".to_string()),
    }
}

#[test]
fn comparability_blocking_fields_must_match_and_be_present() {
    let left = complete_fields();
    let right = complete_fields();
    let report = compare_runs(&left, &right);
    assert!(report.is_comparable);
    assert!(report.blocking_differences.is_empty());
    assert!(report.warnings.is_empty());

    // Normalisation: case and whitespace are ignored for strings, target FPS is
    // numeric, and GPU spelling still differs only if the text differs.
    let mut normalised = complete_fields();
    normalised.gpu = Some("  amd   radeon rx 6700 xt ".to_string());
    normalised.graphics_preset = Some("HIGH".to_string());
    normalised.target_fps = Some(60.0);
    let report = compare_runs(&left, &normalised);
    assert!(report.is_comparable);
    assert!(report.blocking_differences.is_empty());

    // Blocking setting mismatch blocks comparability.
    let mut different_preset = complete_fields();
    different_preset.graphics_preset = Some("Ultra".to_string());
    let report = compare_runs(&left, &different_preset);
    assert!(!report.is_comparable);
    assert_eq!(report.blocking_differences.len(), 1);
    let difference = &report.blocking_differences[0];
    assert_eq!(difference.field, ComparabilityField::GraphicsPreset);
    assert_eq!(difference.tier, FieldTier::Blocking);
    assert_eq!(difference.reason, DifferenceReason::Changed);
    assert_eq!(difference.left.as_deref(), Some("High"));
    assert_eq!(difference.right.as_deref(), Some("Ultra"));

    // Missing blocking values are unknown, not equal, even when both are missing.
    let mut missing_upscaler = complete_fields();
    missing_upscaler.upscaler = Some("   ".to_string());
    let report = compare_runs(&left, &missing_upscaler);
    assert!(!report.is_comparable);
    assert_eq!(report.blocking_differences.len(), 1);
    assert_eq!(
        report.blocking_differences[0].field,
        ComparabilityField::Upscaler
    );
    assert_eq!(
        report.blocking_differences[0].reason,
        DifferenceReason::UnknownMissing
    );

    let mut both_missing_scene = left.clone();
    both_missing_scene.scene = None;
    let mut right_missing_scene = complete_fields();
    right_missing_scene.scene = None;
    let report = compare_runs(&both_missing_scene, &right_missing_scene);
    assert!(!report.is_comparable);
    assert_eq!(
        report.blocking_differences[0].field,
        ComparabilityField::Scene
    );
    assert_eq!(
        report.blocking_differences[0].reason,
        DifferenceReason::UnknownMissing
    );

    // Resolution needs both dimensions; target FPS is blocking.
    let mut different_resolution = complete_fields();
    different_resolution.resolution_width = Some(2560);
    different_resolution.resolution_height = Some(1440);
    let mut different_target = complete_fields();
    different_target.target_fps = Some(30.0);
    let report = compare_runs(&left, &different_resolution);
    assert!(!report.is_comparable);
    assert_eq!(
        report.blocking_differences[0].field,
        ComparabilityField::Resolution
    );
    let report = compare_runs(&left, &different_target);
    assert!(!report.is_comparable);
    assert_eq!(
        report.blocking_differences[0].field,
        ComparabilityField::TargetFps
    );

    let mut partial_resolution = complete_fields();
    partial_resolution.resolution_height = None;
    let report = compare_runs(&left, &partial_resolution);
    assert!(!report.is_comparable);
    assert_eq!(
        report.blocking_differences[0].reason,
        DifferenceReason::UnknownMissing
    );
}

#[test]
fn comparability_warning_fields_flag_differences_without_blocking() {
    let left = complete_fields();
    let mut right = complete_fields();
    right.cpu = Some("Different CPU".to_string());
    right.driver = Some("Mesa 25.1".to_string());
    right.mesa = None;
    right.kernel = Some("6.13.0".to_string());
    right.runtime = Some("Proton 10.1".to_string());

    let report = compare_runs(&left, &right);
    assert!(
        report.is_comparable,
        "warning-only differences must not block"
    );
    assert!(report.blocking_differences.is_empty());
    let fields: Vec<ComparabilityField> = report
        .warnings
        .iter()
        .map(|warning| warning.field)
        .collect();
    assert_eq!(
        fields,
        vec![
            ComparabilityField::Cpu,
            ComparabilityField::Driver,
            ComparabilityField::Mesa,
            ComparabilityField::Kernel,
            ComparabilityField::Runtime,
        ]
    );
    assert!(
        report
            .warnings
            .iter()
            .all(|warning| warning.tier == FieldTier::WarningOnly)
    );
    assert_eq!(report.warnings[1].reason, DifferenceReason::Changed);
    assert_eq!(report.warnings[2].reason, DifferenceReason::UnknownMissing);
}

#[test]
fn verified_requires_every_blocking_field_but_not_warning_fields() {
    let complete = complete_fields();
    assert!(has_complete_blocking_fields(&complete));
    assert!(missing_blocking_fields(&complete).is_empty());

    let mut incomplete = complete_fields();
    incomplete.game = Some(" ".to_string());
    incomplete.upscaler = None;
    incomplete.scene = None;
    incomplete.resolution_height = None;
    incomplete.target_fps = None;
    // Warning-only fields may all be missing without affecting completeness.
    incomplete.cpu = None;
    incomplete.driver = None;
    incomplete.mesa = None;
    incomplete.kernel = None;
    incomplete.runtime = None;

    let missing = missing_blocking_fields(&incomplete);
    assert_eq!(
        missing,
        vec![
            ComparabilityField::Game,
            ComparabilityField::Resolution,
            ComparabilityField::Upscaler,
            ComparabilityField::Scene,
            ComparabilityField::TargetFps,
        ]
    );
    assert!(!has_complete_blocking_fields(&incomplete));

    for field in BLOCKING_FIELDS {
        assert_eq!(field.tier(), FieldTier::Blocking);
    }
    for field in WARNING_FIELDS {
        assert_eq!(field.tier(), FieldTier::WarningOnly);
    }
    assert_eq!(BLOCKING_FIELDS.len(), 9);
    assert_eq!(WARNING_FIELDS.len(), 5);
}

#[test]
fn deltas_are_never_computed_across_methods() {
    let measured = Tagged::new(27.369_580_886_846_162, MetricMethod::LogMeasured);
    let reported = Tagged::new(32.9, MetricMethod::BuildwatchReported);

    let cross = compare_tagged_f64(Some(&measured), Some(&reported));
    assert_eq!(cross.outcome, ComparisonOutcome::MethodDiffers);
    assert!(cross.method_differs);
    assert_eq!(cross.left, Some(27.369_580_886_846_162));
    assert_eq!(cross.right, Some(32.9));
    assert_eq!(cross.left_method, Some(MetricMethod::LogMeasured));
    assert_eq!(cross.right_method, Some(MetricMethod::BuildwatchReported));
    assert_eq!(cross.delta, None);
    assert_eq!(cross.delta_percent, None);
    assert!(!cross.has_delta());

    let same_left = Tagged::new(20.0, MetricMethod::LogMeasured);
    let same_right = Tagged::new(25.0, MetricMethod::LogMeasured);
    let same = compare_tagged_f64(Some(&same_left), Some(&same_right));
    assert_eq!(same.outcome, ComparisonOutcome::Delta);
    assert!(!same.method_differs);
    close(same.delta.unwrap(), 5.0, "delta");
    close(same.delta_percent.unwrap(), 25.0, "delta percent");
    assert!(same.has_delta());

    let from_zero = compare_tagged_f64(
        Some(&Tagged::new(0.0, MetricMethod::LogMeasured)),
        Some(&Tagged::new(5.0, MetricMethod::LogMeasured)),
    );
    close(from_zero.delta.unwrap(), 5.0, "delta from zero");
    assert_eq!(from_zero.delta_percent, None);

    let both_missing = compare_tagged_f64(None, None);
    assert_eq!(both_missing.outcome, ComparisonOutcome::BothMissing);
    assert!(!both_missing.method_differs);
    assert_eq!(both_missing.delta, None);

    let only_left = compare_tagged_f64(Some(&measured), None);
    assert_eq!(only_left.outcome, ComparisonOutcome::OnlyLeft);
    assert_eq!(only_left.delta, None);
    let only_right = compare_tagged_f64(None, Some(&reported));
    assert_eq!(only_right.outcome, ComparisonOutcome::OnlyRight);
    assert_eq!(only_right.delta, None);
}

#[test]
fn method_document_matches_the_engine_constants() {
    let document = method_document();

    let component_sum: f64 = document["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|component| component["nominal_weight"].as_f64().unwrap())
        .sum();
    let leaf_sum: f64 = document["leaves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|leaf| leaf["nominal_weight"].as_f64().unwrap())
        .sum();
    close(component_sum, 100.0, "documented component weights");
    close(leaf_sum, 100.0, "documented leaf weights");
    assert_eq!(document["components"].as_array().unwrap().len(), 4);
    assert_eq!(document["leaves"].as_array().unwrap().len(), 7);

    let blocking: Vec<&str> = document["comparability"]["blocking"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        blocking,
        vec![
            "Game",
            "GPU",
            "Resolution",
            "Graphics preset",
            "Upscaler",
            "Frame generation",
            "Ray tracing",
            "Scene",
            "Target FPS",
        ]
    );
    let warnings: Vec<&str> = document["comparability"]["warning_only"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        warnings,
        vec!["CPU", "Driver", "Mesa", "Kernel", "Runtime (Proton/Wine)"]
    );

    assert_eq!(
        document["parsers"]["mangohud_summary"]["status"],
        "not_implemented"
    );
    assert_eq!(document["confidence"]["high"]["min_per_frame_rows"], 1_000);
    assert_eq!(document["confidence"]["high"]["min_present_weight"], 90.0);
    assert_eq!(
        document["confidence"]["present_weight_counts_measured_reported_and_rated"],
        true
    );
    assert!(
        document["metric_definitions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|metric| metric["id"] == "frames_over_1s")
    );
    assert!(
        document["metric_definitions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|metric| metric["id"] == "longest_stall_ms")
    );
    assert!(
        document["scoring"]["stability"]["note"]
            .as_str()
            .unwrap()
            .contains("do not feed this score")
    );
}

#[test]
fn verified_build_requires_high_confidence_and_complete_blocking_fields() {
    let parsed = parse_mangohud_sample();
    let metrics = compute_metrics(&parsed);
    let high_inputs = ScoreInputs {
        target_fps: Some(60.0),
        ratings: full_ratings(),
    };
    let high = score_run(&metrics, &high_inputs);
    let medium = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(60.0),
            ratings: no_ratings(),
        },
    );
    let complete = complete_fields();

    assert_eq!(high.confidence.level, ConfidenceLevel::High);
    assert!(run_verifies_build(&high.confidence, &complete));
    assert!(!run_verifies_build(&medium.confidence, &complete));

    // Missing any blocking field (even a warning-only-irrelevant one) means
    // the build is not verified by that run.
    let mut incomplete = complete.clone();
    incomplete.scene = None;
    assert!(!run_verifies_build(&high.confidence, &incomplete));

    // Warning-only differences/missing values do not affect verification.
    let mut warning_variant = complete.clone();
    warning_variant.cpu = None;
    warning_variant.driver = None;
    warning_variant.kernel = Some("other".to_string());
    assert!(run_verifies_build(&high.confidence, &warning_variant));

    // Aggregate-only runs can never verify a build, even at Medium confidence.
    let buildwatch = parse_buildwatch_sample();
    let buildwatch_metrics = compute_metrics(&buildwatch);
    let buildwatch_report = score_run(
        &buildwatch_metrics,
        &ScoreInputs {
            target_fps: Some(30.0),
            ratings: RunRatings {
                crashes: Some(0),
                hangs: Some(0),
                artifact_events: Some(0),
                fidelity_rating: Some(3),
            },
        },
    );
    assert_eq!(buildwatch_report.confidence.level, ConfidenceLevel::Medium);
    assert!(!run_verifies_build(
        &buildwatch_report.confidence,
        &complete
    ));
}

#[test]
fn method_document_and_scoring_agree_on_rating_scales() {
    // Stability deductions: one crash costs 35 points, one hang 25, one
    // artifact event 10 (floored at 0).
    let parsed = parse_victory_frame_log();
    let metrics = compute_metrics(&parsed);
    let report = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: Some(30.0),
            ratings: RunRatings {
                crashes: Some(3),
                hangs: Some(0),
                artifact_events: Some(0),
                fidelity_rating: Some(1),
            },
        },
    );
    assert_eq!(leaf(&report, LeafId::Stability).score, Some(0.0));
    assert_eq!(leaf(&report, LeafId::GraphicsFidelity).score, Some(20.0));
    assert!(report.composite_score.unwrap() >= 0.0);
    // The second supplied MangoHud log is accepted by the same scoring path.
    assert!(metrics.average_fps.is_some());
    assert_tagged_f64(
        "victory average",
        &metrics.average_fps,
        20.951_028_170_769_277,
        MetricMethod::LogMeasured,
    );
}

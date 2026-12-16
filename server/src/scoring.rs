//! Published scoring engine.
//!
//! Nominal weights (sum = 100):
//! * Performance 40: Average FPS 20, 1% low 12, 0.1% low 8.
//! * Frame pacing 25: frametime tail p99/p50 15, stutter rate 10.
//! * Stability 20: manual incident counts.
//! * Graphics fidelity 15: manual 1-5 rating.
//!
//! Leaves with no evidence are omitted and the remaining weights are
//! renormalised. Every present leaf records whether it was measured from the
//! log, reported by BuildWatch, or rated by the tester. Confidence is based on
//! the fraction of nominal weight present (all three evidence kinds count) and
//! the number of per-frame rows. The measured-only share is reported separately.

use serde::{Deserialize, Serialize};

use crate::comparability::{ComparabilityFields, has_complete_blocking_fields};
use crate::metrics::RunMetrics;
use crate::model::{Evidence, MetricMethod};

pub const SCORE_VERSION: &str = "score-v1";
pub const NOMINAL_WEIGHT: f64 = 100.0;

pub const WEIGHT_PERFORMANCE: f64 = 40.0;
pub const WEIGHT_FRAME_PACING: f64 = 25.0;
pub const WEIGHT_STABILITY: f64 = 20.0;
pub const WEIGHT_GRAPHICS_FIDELITY: f64 = 15.0;

pub const WEIGHT_AVERAGE_FPS: f64 = 20.0;
pub const WEIGHT_ONE_PERCENT_LOW: f64 = 12.0;
pub const WEIGHT_POINT_ONE_PERCENT_LOW: f64 = 8.0;
pub const WEIGHT_PACING_TAIL: f64 = 15.0;
pub const WEIGHT_PACING_STUTTER: f64 = 10.0;
pub const WEIGHT_STABILITY_LEAF: f64 = 20.0;
pub const WEIGHT_FIDELITY_LEAF: f64 = 15.0;

pub const PACING_RATIO_BEST: f64 = 1.25;
pub const PACING_RATIO_WORST: f64 = 2.50;
pub const STUTTER_RATE_PER_1000_FOR_ZERO: f64 = 20.0;
pub const STABILITY_CRASH_DEDUCTION: f64 = 35.0;
pub const STABILITY_HANG_DEDUCTION: f64 = 25.0;
pub const STABILITY_ARTIFACT_DEDUCTION: f64 = 10.0;
pub const FIDELITY_POINTS_PER_STAR: f64 = 20.0;

pub const CONFIDENCE_HIGH_MIN_FRAMES: u64 = 1_000;
pub const CONFIDENCE_MEDIUM_MIN_FRAMES: u64 = 100;
pub const CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT: f64 = 90.0;
pub const CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_1000_PLUS: f64 = 65.0;
pub const CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_FEWER_FRAMES: f64 = 90.0;
pub const CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_AGGREGATE: f64 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentId {
    Performance,
    FramePacing,
    Stability,
    GraphicsFidelity,
}

pub const COMPONENT_ORDER: [ComponentId; 4] = [
    ComponentId::Performance,
    ComponentId::FramePacing,
    ComponentId::Stability,
    ComponentId::GraphicsFidelity,
];

impl ComponentId {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::FramePacing => "frame_pacing",
            Self::Stability => "stability",
            Self::GraphicsFidelity => "graphics_fidelity",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::FramePacing => "Frame pacing",
            Self::Stability => "Stability",
            Self::GraphicsFidelity => "Graphics fidelity",
        }
    }

    pub const fn nominal_weight(self) -> f64 {
        match self {
            Self::Performance => WEIGHT_PERFORMANCE,
            Self::FramePacing => WEIGHT_FRAME_PACING,
            Self::Stability => WEIGHT_STABILITY,
            Self::GraphicsFidelity => WEIGHT_GRAPHICS_FIDELITY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeafId {
    AverageFps,
    OnePercentLow,
    PointOnePercentLow,
    PacingTail,
    PacingStutter,
    Stability,
    GraphicsFidelity,
}

pub const LEAF_ORDER: [LeafId; 7] = [
    LeafId::AverageFps,
    LeafId::OnePercentLow,
    LeafId::PointOnePercentLow,
    LeafId::PacingTail,
    LeafId::PacingStutter,
    LeafId::Stability,
    LeafId::GraphicsFidelity,
];

impl LeafId {
    pub const fn key(self) -> &'static str {
        match self {
            Self::AverageFps => "average_fps",
            Self::OnePercentLow => "one_percent_low",
            Self::PointOnePercentLow => "point_one_percent_low",
            Self::PacingTail => "pacing_tail",
            Self::PacingStutter => "pacing_stutter",
            Self::Stability => "stability",
            Self::GraphicsFidelity => "graphics_fidelity",
        }
    }

    pub const fn component(self) -> ComponentId {
        match self {
            Self::AverageFps | Self::OnePercentLow | Self::PointOnePercentLow => {
                ComponentId::Performance
            }
            Self::PacingTail | Self::PacingStutter => ComponentId::FramePacing,
            Self::Stability => ComponentId::Stability,
            Self::GraphicsFidelity => ComponentId::GraphicsFidelity,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AverageFps => "Average FPS",
            Self::OnePercentLow => "1% low",
            Self::PointOnePercentLow => "0.1% low",
            Self::PacingTail => "Frametime tail (p99/p50)",
            Self::PacingStutter => "Stutter rate",
            Self::Stability => "Stability incidents",
            Self::GraphicsFidelity => "Graphics fidelity",
        }
    }

    pub const fn nominal_weight(self) -> f64 {
        match self {
            Self::AverageFps => WEIGHT_AVERAGE_FPS,
            Self::OnePercentLow => WEIGHT_ONE_PERCENT_LOW,
            Self::PointOnePercentLow => WEIGHT_POINT_ONE_PERCENT_LOW,
            Self::PacingTail => WEIGHT_PACING_TAIL,
            Self::PacingStutter => WEIGHT_PACING_STUTTER,
            Self::Stability => WEIGHT_STABILITY_LEAF,
            Self::GraphicsFidelity => WEIGHT_FIDELITY_LEAF,
        }
    }
}

/// Manual inputs for a run. All stability counts must be supplied together to
/// count as rated; the fidelity rating is 1-5.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RunRatings {
    pub crashes: Option<u32>,
    pub hangs: Option<u32>,
    pub artifact_events: Option<u32>,
    pub fidelity_rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScoreInputs {
    /// Target FPS used to normalise the three performance leaves. Required for
    /// any performance leaf to score.
    pub target_fps: Option<f64>,
    pub ratings: RunRatings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceLevel {
    High,
    Medium,
    Low,
}

impl ConfidenceLevel {
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeafScore {
    pub id: LeafId,
    pub component: ComponentId,
    pub label: String,
    pub nominal_weight: f64,
    pub present: bool,
    pub score: Option<f64>,
    /// Percentage of the *present* weight that this leaf carries after
    /// renormalisation (not percentage points of the 100-point nominal scale).
    pub effective_weight_pct: Option<f64>,
    /// Points this leaf adds to the composite score. Present contributions sum
    /// to the composite score.
    pub contribution: Option<f64>,
    pub evidence: Option<Evidence>,
    pub evidence_label: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentScore {
    pub id: ComponentId,
    pub label: String,
    pub nominal_weight: f64,
    /// Sum of nominal leaf weights present in this component.
    pub present_weight: f64,
    /// Weighted mean of the component's present leaves, renormalised within
    /// the component. None if no leaf is present.
    pub score: Option<f64>,
    /// Distinct evidence kinds among present leaves, in leaf order.
    pub evidence: Vec<Evidence>,
    /// Human-readable labels for `evidence` ("measured from log",
    /// "reported (BuildWatch)", "rated by me").
    pub evidence_labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfidenceReport {
    pub level: ConfidenceLevel,
    /// Per-frame rows used for the frame threshold; None for aggregate-only
    /// logs such as BuildWatch.
    pub per_frame_rows: Option<u64>,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreReport {
    pub score_version: String,
    pub composite_score: Option<f64>,
    pub nominal_weight: f64,
    /// Sum of nominal weights of present leaves (measured + reported + rated).
    pub present_weight: f64,
    /// Sum of nominal weights of present leaves that were measured from a
    /// MangoHud per-frame log. Reported and rated evidence is not included.
    pub measured_only_weight: f64,
    pub reported_weight: f64,
    pub rated_weight: f64,
    pub confidence: ConfidenceReport,
    pub components: Vec<ComponentScore>,
    pub leaves: Vec<LeafScore>,
}

struct LeafDraft {
    id: LeafId,
    score: Option<f64>,
    evidence: Option<Evidence>,
    reason: Option<String>,
}

impl LeafDraft {
    fn scored(id: LeafId, score: f64, evidence: Evidence) -> Self {
        debug_assert!(score.is_finite());
        Self {
            id,
            score: Some(score.clamp(0.0, 100.0)),
            evidence: Some(evidence),
            reason: None,
        }
    }

    fn missing(id: LeafId, reason: impl Into<String>) -> Self {
        Self {
            id,
            score: None,
            evidence: None,
            reason: Some(reason.into()),
        }
    }
}

fn evidence_for(method: MetricMethod) -> Evidence {
    Evidence::from_metric_method(method)
}

fn performance_leaf(
    id: LeafId,
    metric: Option<&crate::model::Tagged<f64>>,
    target_fps: Option<f64>,
    missing_metric_reason: &str,
) -> LeafDraft {
    let Some(metric) = metric else {
        return LeafDraft::missing(id, missing_metric_reason);
    };
    let Some(target) = target_fps.filter(|target| target.is_finite() && *target > 0.0) else {
        return LeafDraft::missing(
            id,
            "Target FPS is not set, so performance cannot be scored against a target",
        );
    };
    if !metric.value.is_finite() || metric.value < 0.0 {
        return LeafDraft::missing(id, "Metric value is not usable for scoring");
    }
    let score = 100.0 * (metric.value / target).min(1.0);
    LeafDraft::scored(id, score, evidence_for(metric.method))
}

fn pacing_tail_leaf(metrics: &RunMetrics) -> LeafDraft {
    let (Some(p99), Some(p50)) = (
        metrics.frametime_p99_ms.as_ref(),
        metrics.frametime_p50_ms.as_ref(),
    ) else {
        return LeafDraft::missing(
            LeafId::PacingTail,
            "p99 and p50 frametimes are not both available",
        );
    };
    if p99.method != p50.method {
        return LeafDraft::missing(
            LeafId::PacingTail,
            "p99 and p50 use different methods; no pacing score is computed from mixed methods",
        );
    }
    if !(p99.value.is_finite() && p50.value.is_finite() && p50.value > 0.0) {
        return LeafDraft::missing(
            LeafId::PacingTail,
            "p99 and p50 frametimes are not usable for scoring",
        );
    }
    let ratio = p99.value / p50.value;
    let score = 100.0
        * ((PACING_RATIO_WORST - ratio) / (PACING_RATIO_WORST - PACING_RATIO_BEST)).clamp(0.0, 1.0);
    LeafDraft::scored(LeafId::PacingTail, score, evidence_for(p99.method))
}

fn pacing_stutter_leaf(metrics: &RunMetrics) -> LeafDraft {
    let Some(stutter) = metrics.stutter_count.as_ref() else {
        return LeafDraft::missing(
            LeafId::PacingStutter,
            "Stutter count is not available (needs a per-frame log with at least 31 frames)",
        );
    };
    let Some(frame_count) = metrics.frame_count.as_ref() else {
        return LeafDraft::missing(
            LeafId::PacingStutter,
            "Per-frame row count is unavailable, so stutter rate cannot be scored",
        );
    };
    if stutter.method != frame_count.method {
        return LeafDraft::missing(
            LeafId::PacingStutter,
            "Stutter count and frame count use different methods; no stutter score is computed",
        );
    }
    if frame_count.value == 0 {
        return LeafDraft::missing(
            LeafId::PacingStutter,
            "Per-frame row count is zero, so stutter rate cannot be scored",
        );
    }
    let rate_per_1000 = 1000.0 * stutter.value as f64 / frame_count.value as f64;
    let score = 100.0 * (1.0 - rate_per_1000 / STUTTER_RATE_PER_1000_FOR_ZERO).clamp(0.0, 1.0);
    LeafDraft::scored(LeafId::PacingStutter, score, evidence_for(stutter.method))
}

fn stability_leaf(ratings: &RunRatings) -> LeafDraft {
    match (ratings.crashes, ratings.hangs, ratings.artifact_events) {
        (None, None, None) => LeafDraft::missing(LeafId::Stability, "Stability has not been rated"),
        (Some(crashes), Some(hangs), Some(artifact_events)) => {
            let deductions = STABILITY_CRASH_DEDUCTION * crashes as f64
                + STABILITY_HANG_DEDUCTION * hangs as f64
                + STABILITY_ARTIFACT_DEDUCTION * artifact_events as f64;
            LeafDraft::scored(
                LeafId::Stability,
                (100.0 - deductions).clamp(0.0, 100.0),
                Evidence::RatedByMe,
            )
        }
        _ => LeafDraft::missing(
            LeafId::Stability,
            "Stability rating is incomplete; crashes, hangs and artifact events must all be recorded",
        ),
    }
}

fn fidelity_leaf(ratings: &RunRatings) -> LeafDraft {
    match ratings.fidelity_rating {
        None => LeafDraft::missing(
            LeafId::GraphicsFidelity,
            "Graphics fidelity has not been rated",
        ),
        Some(rating @ 1..=5) => LeafDraft::scored(
            LeafId::GraphicsFidelity,
            FIDELITY_POINTS_PER_STAR * rating as f64,
            Evidence::RatedByMe,
        ),
        Some(_) => LeafDraft::missing(
            LeafId::GraphicsFidelity,
            "Graphics fidelity rating must be between 1 and 5",
        ),
    }
}

fn weight_text(weight: f64) -> String {
    format!("{weight:.1}")
}

fn aggregate_high_failures(rows: Option<u64>, present_weight: f64) -> Vec<String> {
    match rows {
        None => vec!["Not High: aggregate-only logs have no per-frame rows".to_string()],
        Some(rows) => {
            let mut reasons = Vec::new();
            if rows < CONFIDENCE_HIGH_MIN_FRAMES {
                reasons.push(format!(
                    "Not High: {rows} per-frame rows; at least {} are required",
                    CONFIDENCE_HIGH_MIN_FRAMES
                ));
            }
            if present_weight < CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT {
                reasons.push(format!(
                    "Not High: only {} nominal weight points present; at least {} are required",
                    weight_text(present_weight),
                    weight_text(CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT)
                ));
            }
            reasons
        }
    }
}

fn confidence_report(
    per_frame_rows: Option<u64>,
    present_weight: f64,
    measured_only_weight: f64,
) -> ConfidenceReport {
    let has_per_frame_rows = per_frame_rows.is_some();
    let rows = per_frame_rows.unwrap_or(0);

    let high = has_per_frame_rows
        && rows >= CONFIDENCE_HIGH_MIN_FRAMES
        && present_weight >= CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT;

    let medium = if has_per_frame_rows {
        rows >= CONFIDENCE_MEDIUM_MIN_FRAMES
            && (present_weight >= CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_FEWER_FRAMES
                || (rows >= CONFIDENCE_HIGH_MIN_FRAMES
                    && present_weight >= CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_1000_PLUS))
    } else {
        present_weight >= CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_AGGREGATE
    };

    let level = if high {
        ConfidenceLevel::High
    } else if medium {
        ConfidenceLevel::Medium
    } else {
        ConfidenceLevel::Low
    };

    let mut reasons = Vec::new();
    match per_frame_rows {
        Some(rows) => reasons.push(format!(
            "{rows} per-frame row(s): High needs at least {}{}",
            CONFIDENCE_HIGH_MIN_FRAMES,
            if rows >= CONFIDENCE_HIGH_MIN_FRAMES {
                " (met)"
            } else {
                " (not met)"
            }
        )),
        None => reasons.push(
            "Aggregate-only log: no per-frame rows, so High confidence is not possible".to_string(),
        ),
    }
    reasons.push(format!(
        "{} of 100 nominal weight points present (measured-only {}): High needs at least {}, Medium needs at least {} for logs with 1,000+ rows, and at least {} for 100-999-row per-frame logs or aggregate-only logs",
        weight_text(present_weight),
        weight_text(measured_only_weight),
        weight_text(CONFIDENCE_HIGH_MIN_PRESENT_WEIGHT),
        weight_text(CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_1000_PLUS),
        weight_text(CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_FEWER_FRAMES),
    ));

    match level {
        ConfidenceLevel::High => {}
        ConfidenceLevel::Medium => {
            reasons.extend(aggregate_high_failures(per_frame_rows, present_weight));
        }
        ConfidenceLevel::Low => {
            reasons.extend(aggregate_high_failures(per_frame_rows, present_weight));
            match per_frame_rows {
                None => reasons.push(format!(
                    "Not Medium: aggregate-only logs need at least {} weight points present (currently {})",
                    weight_text(CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_AGGREGATE),
                    weight_text(present_weight)
                )),
                Some(rows) if rows < CONFIDENCE_MEDIUM_MIN_FRAMES => reasons.push(format!(
                    "Not Medium: {rows} per-frame rows; at least {} are required",
                    CONFIDENCE_MEDIUM_MIN_FRAMES
                )),
                Some(rows) if rows >= CONFIDENCE_HIGH_MIN_FRAMES => reasons.push(format!(
                    "Not Medium: only {} nominal weight points present; logs with 1,000+ rows need at least {}",
                    weight_text(present_weight),
                    weight_text(CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_1000_PLUS)
                )),
                Some(_) => reasons.push(format!(
                    "Not Medium: only {} nominal weight points present; logs with 100-999 rows need at least {}",
                    weight_text(present_weight),
                    weight_text(CONFIDENCE_MEDIUM_MIN_PRESENT_WEIGHT_FEWER_FRAMES)
                )),
            }
        }
    }

    ConfidenceReport {
        level,
        per_frame_rows,
        reasons,
    }
}

/// Verified-build rule: a build is verified when it has a High-confidence
/// per-frame run with every blocking comparability field filled in.
pub fn run_verifies_build(confidence: &ConfidenceReport, fields: &ComparabilityFields) -> bool {
    confidence.level == ConfidenceLevel::High
        && confidence.per_frame_rows.is_some()
        && has_complete_blocking_fields(fields)
}

/// Score a run from computed metrics plus target and manual ratings.
pub fn score_run(metrics: &RunMetrics, inputs: &ScoreInputs) -> ScoreReport {
    let target = inputs.target_fps;
    let ratings = &inputs.ratings;

    let drafts = vec![
        performance_leaf(
            LeafId::AverageFps,
            metrics.average_fps.as_ref(),
            target,
            "Average FPS is not available in this log",
        ),
        performance_leaf(
            LeafId::OnePercentLow,
            metrics.one_percent_low_fps.as_ref(),
            target,
            "1% low is not available in this log",
        ),
        performance_leaf(
            LeafId::PointOnePercentLow,
            metrics.point_one_percent_low_fps.as_ref(),
            target,
            "0.1% low is not available in this log",
        ),
        pacing_tail_leaf(metrics),
        pacing_stutter_leaf(metrics),
        stability_leaf(ratings),
        fidelity_leaf(ratings),
    ];

    let present_weight: f64 = drafts
        .iter()
        .filter(|draft| draft.score.is_some())
        .map(|draft| draft.id.nominal_weight())
        .sum();

    let weighted_total: f64 = drafts
        .iter()
        .filter_map(|draft| draft.score.map(|score| score * draft.id.nominal_weight()))
        .sum();
    let composite_score = (present_weight > 0.0).then(|| weighted_total / present_weight);

    let mut measured_only_weight = 0.0;
    let mut reported_weight = 0.0;
    let mut rated_weight = 0.0;

    let mut leaves = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let nominal_weight = draft.id.nominal_weight();
        let present = draft.score.is_some();
        let effective_weight_pct = match (present, present_weight > 0.0) {
            (true, true) => Some(nominal_weight / present_weight * 100.0),
            _ => None,
        };
        let contribution = match (draft.score, present_weight > 0.0) {
            (Some(score), true) => Some(score * nominal_weight / present_weight),
            _ => None,
        };
        let evidence = if present { draft.evidence } else { None };
        if present {
            match evidence.expect("present leaves always carry evidence") {
                Evidence::MeasuredFromLog => measured_only_weight += nominal_weight,
                Evidence::BuildwatchReported => reported_weight += nominal_weight,
                Evidence::RatedByMe => rated_weight += nominal_weight,
            }
        }
        leaves.push(LeafScore {
            id: draft.id,
            component: draft.id.component(),
            label: draft.id.label().to_string(),
            nominal_weight,
            present,
            score: draft.score,
            effective_weight_pct,
            contribution,
            evidence,
            evidence_label: evidence.map(|evidence| evidence.label().to_string()),
            reason: draft.reason,
        });
    }

    let mut components = Vec::with_capacity(COMPONENT_ORDER.len());
    for component in COMPONENT_ORDER {
        let component_leaves: Vec<&LeafScore> = leaves
            .iter()
            .filter(|leaf| leaf.component == component && leaf.present)
            .collect();
        let component_present_weight: f64 = component_leaves
            .iter()
            .map(|leaf| leaf.nominal_weight)
            .sum();
        let component_score = if component_present_weight > 0.0 {
            Some(
                component_leaves
                    .iter()
                    .filter_map(|leaf| leaf.score.map(|score| score * leaf.nominal_weight))
                    .sum::<f64>()
                    / component_present_weight,
            )
        } else {
            None
        };
        let mut evidence = Vec::new();
        for leaf in &component_leaves {
            if let Some(kind) = leaf.evidence
                && !evidence.contains(&kind)
            {
                evidence.push(kind);
            }
        }
        let evidence_labels = evidence
            .iter()
            .map(|kind| kind.label().to_string())
            .collect();
        components.push(ComponentScore {
            id: component,
            label: component.label().to_string(),
            nominal_weight: component.nominal_weight(),
            present_weight: component_present_weight,
            score: component_score,
            evidence,
            evidence_labels,
        });
    }

    let per_frame_rows = metrics
        .frame_count
        .as_ref()
        .and_then(|count| (count.method == MetricMethod::LogMeasured).then_some(count.value));
    let confidence = confidence_report(per_frame_rows, present_weight, measured_only_weight);

    ScoreReport {
        score_version: SCORE_VERSION.to_string(),
        composite_score,
        nominal_weight: NOMINAL_WEIGHT,
        present_weight,
        measured_only_weight,
        reported_weight,
        rated_weight,
        confidence,
        components,
        leaves,
    }
}

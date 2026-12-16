//! Two-tier run comparability.
//!
//! Blocking fields must match and be non-missing for runs to be comparable:
//! game, GPU, resolution, graphics preset, upscaler, frame generation, ray
//! tracing, scene and target FPS. Missing blocking values are unknown, not
//! equal.
//!
//! Warning-only fields do not block a winner but are shown as flagged
//! differences: CPU, driver, Mesa, kernel and Proton/Wine/runtime.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparabilityField {
    Game,
    Gpu,
    Resolution,
    GraphicsPreset,
    Upscaler,
    FrameGeneration,
    RayTracing,
    Scene,
    TargetFps,
    Cpu,
    Driver,
    Mesa,
    Kernel,
    Runtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldTier {
    Blocking,
    WarningOnly,
}

impl ComparabilityField {
    pub const fn tier(self) -> FieldTier {
        match self {
            Self::Game
            | Self::Gpu
            | Self::Resolution
            | Self::GraphicsPreset
            | Self::Upscaler
            | Self::FrameGeneration
            | Self::RayTracing
            | Self::Scene
            | Self::TargetFps => FieldTier::Blocking,
            Self::Cpu | Self::Driver | Self::Mesa | Self::Kernel | Self::Runtime => {
                FieldTier::WarningOnly
            }
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::Gpu => "GPU",
            Self::Resolution => "Resolution",
            Self::GraphicsPreset => "Graphics preset",
            Self::Upscaler => "Upscaler",
            Self::FrameGeneration => "Frame generation",
            Self::RayTracing => "Ray tracing",
            Self::Scene => "Scene",
            Self::TargetFps => "Target FPS",
            Self::Cpu => "CPU",
            Self::Driver => "Driver",
            Self::Mesa => "Mesa",
            Self::Kernel => "Kernel",
            Self::Runtime => "Runtime (Proton/Wine)",
        }
    }
}

pub const BLOCKING_FIELDS: [ComparabilityField; 9] = [
    ComparabilityField::Game,
    ComparabilityField::Gpu,
    ComparabilityField::Resolution,
    ComparabilityField::GraphicsPreset,
    ComparabilityField::Upscaler,
    ComparabilityField::FrameGeneration,
    ComparabilityField::RayTracing,
    ComparabilityField::Scene,
    ComparabilityField::TargetFps,
];

pub const WARNING_FIELDS: [ComparabilityField; 5] = [
    ComparabilityField::Cpu,
    ComparabilityField::Driver,
    ComparabilityField::Mesa,
    ComparabilityField::Kernel,
    ComparabilityField::Runtime,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceReason {
    /// Both values are present (after normalisation) and differ.
    Changed,
    /// At least one side is missing or empty, so equality is unknown.
    UnknownMissing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldDifference {
    pub field: ComparabilityField,
    pub label: String,
    pub tier: FieldTier,
    pub left: Option<String>,
    pub right: Option<String>,
    pub reason: DifferenceReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparabilityReport {
    /// True when there are no blocking differences (changed or missing).
    pub is_comparable: bool,
    pub blocking_differences: Vec<FieldDifference>,
    /// Flagged differences in warning-only fields. These never change
    /// `is_comparable`.
    pub warnings: Vec<FieldDifference>,
}

/// Run metadata used for comparability. Strings may be empty or whitespace;
/// they are treated as missing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ComparabilityFields {
    pub game: Option<String>,
    pub gpu: Option<String>,
    pub resolution_width: Option<u32>,
    pub resolution_height: Option<u32>,
    pub graphics_preset: Option<String>,
    pub upscaler: Option<String>,
    pub frame_generation: Option<String>,
    pub ray_tracing: Option<String>,
    pub scene: Option<String>,
    pub target_fps: Option<f64>,
    // Warning-only fields.
    pub cpu: Option<String>,
    pub driver: Option<String>,
    pub mesa: Option<String>,
    pub kernel: Option<String>,
    pub runtime: Option<String>,
}

fn normalized_string(value: &Option<String>) -> Option<String> {
    let value = value.as_ref()?;
    let normalized = value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    (!normalized.is_empty()).then_some(normalized)
}

fn resolution_pair(width: Option<u32>, height: Option<u32>) -> Option<(u32, u32)> {
    match (width, height) {
        (Some(width), Some(height)) if width > 0 && height > 0 => Some((width, height)),
        _ => None,
    }
}

fn target_display(target: Option<f64>) -> Option<String> {
    let target = target.filter(|value| value.is_finite() && *value > 0.0)?;
    Some(if target.fract() == 0.0 {
        format!("{target:.0}")
    } else {
        target.to_string()
    })
}

fn string_difference(
    field: ComparabilityField,
    left: &Option<String>,
    right: &Option<String>,
) -> Option<FieldDifference> {
    let left_normalized = normalized_string(left);
    let right_normalized = normalized_string(right);
    match (left_normalized, right_normalized) {
        (Some(left_normalized), Some(right_normalized)) if left_normalized == right_normalized => {
            None
        }
        (Some(_), Some(_)) => Some(FieldDifference {
            field,
            label: field.label().to_string(),
            tier: field.tier(),
            left: left.clone(),
            right: right.clone(),
            reason: DifferenceReason::Changed,
        }),
        _ => Some(FieldDifference {
            field,
            label: field.label().to_string(),
            tier: field.tier(),
            left: left.clone(),
            right: right.clone(),
            reason: DifferenceReason::UnknownMissing,
        }),
    }
}

fn resolution_difference(
    left: &ComparabilityFields,
    right: &ComparabilityFields,
) -> Option<FieldDifference> {
    let left_pair = resolution_pair(left.resolution_width, left.resolution_height);
    let right_pair = resolution_pair(right.resolution_width, right.resolution_height);
    let display =
        |pair: Option<(u32, u32)>| pair.map(|(width, height)| format!("{width}x{height}"));
    match (left_pair, right_pair) {
        (Some(left_pair), Some(right_pair)) if left_pair == right_pair => None,
        (Some(_), Some(_)) => Some(FieldDifference {
            field: ComparabilityField::Resolution,
            label: ComparabilityField::Resolution.label().to_string(),
            tier: FieldTier::Blocking,
            left: display(left_pair),
            right: display(right_pair),
            reason: DifferenceReason::Changed,
        }),
        _ => Some(FieldDifference {
            field: ComparabilityField::Resolution,
            label: ComparabilityField::Resolution.label().to_string(),
            tier: FieldTier::Blocking,
            left: display(left_pair),
            right: display(right_pair),
            reason: DifferenceReason::UnknownMissing,
        }),
    }
}

fn target_difference(left: Option<f64>, right: Option<f64>) -> Option<FieldDifference> {
    let left = left.filter(|value| value.is_finite() && *value > 0.0);
    let right = right.filter(|value| value.is_finite() && *value > 0.0);
    match (left, right) {
        (Some(left), Some(right)) if (left - right).abs() <= f64::EPSILON * left.abs().max(1.0) => {
            None
        }
        (Some(_), Some(_)) => Some(FieldDifference {
            field: ComparabilityField::TargetFps,
            label: ComparabilityField::TargetFps.label().to_string(),
            tier: FieldTier::Blocking,
            left: target_display(left),
            right: target_display(right),
            reason: DifferenceReason::Changed,
        }),
        _ => Some(FieldDifference {
            field: ComparabilityField::TargetFps,
            label: ComparabilityField::TargetFps.label().to_string(),
            tier: FieldTier::Blocking,
            left: target_display(left),
            right: target_display(right),
            reason: DifferenceReason::UnknownMissing,
        }),
    }
}

/// Compare two runs using the two-tier rule. The comparison is comparable only
/// when every blocking field is present on both sides and equal after
/// normalisation. Warning-only differences are always reported.
pub fn compare_runs(
    left: &ComparabilityFields,
    right: &ComparabilityFields,
) -> ComparabilityReport {
    let mut blocking_differences = Vec::new();
    let mut warnings = Vec::new();

    let checks: [Option<FieldDifference>; 9] = [
        string_difference(ComparabilityField::Game, &left.game, &right.game),
        string_difference(ComparabilityField::Gpu, &left.gpu, &right.gpu),
        resolution_difference(left, right),
        string_difference(
            ComparabilityField::GraphicsPreset,
            &left.graphics_preset,
            &right.graphics_preset,
        ),
        string_difference(
            ComparabilityField::Upscaler,
            &left.upscaler,
            &right.upscaler,
        ),
        string_difference(
            ComparabilityField::FrameGeneration,
            &left.frame_generation,
            &right.frame_generation,
        ),
        string_difference(
            ComparabilityField::RayTracing,
            &left.ray_tracing,
            &right.ray_tracing,
        ),
        string_difference(ComparabilityField::Scene, &left.scene, &right.scene),
        target_difference(left.target_fps, right.target_fps),
    ];
    blocking_differences.extend(checks.into_iter().flatten());

    let warning_checks: [Option<FieldDifference>; 5] = [
        string_difference(ComparabilityField::Cpu, &left.cpu, &right.cpu),
        string_difference(ComparabilityField::Driver, &left.driver, &right.driver),
        string_difference(ComparabilityField::Mesa, &left.mesa, &right.mesa),
        string_difference(ComparabilityField::Kernel, &left.kernel, &right.kernel),
        string_difference(ComparabilityField::Runtime, &left.runtime, &right.runtime),
    ];
    warnings.extend(warning_checks.into_iter().flatten());

    ComparabilityReport {
        is_comparable: blocking_differences.is_empty(),
        blocking_differences,
        warnings,
    }
}

/// Blocking fields that are missing on a single run. Used to decide whether a
/// High-confidence run can verify a build.
fn push_if_missing_string(
    missing: &mut Vec<ComparabilityField>,
    field: ComparabilityField,
    value: &Option<String>,
) {
    if normalized_string(value).is_none() {
        missing.push(field);
    }
}

pub fn missing_blocking_fields(run: &ComparabilityFields) -> Vec<ComparabilityField> {
    let mut missing = Vec::new();

    push_if_missing_string(&mut missing, ComparabilityField::Game, &run.game);
    push_if_missing_string(&mut missing, ComparabilityField::Gpu, &run.gpu);
    if resolution_pair(run.resolution_width, run.resolution_height).is_none() {
        missing.push(ComparabilityField::Resolution);
    }
    push_if_missing_string(
        &mut missing,
        ComparabilityField::GraphicsPreset,
        &run.graphics_preset,
    );
    push_if_missing_string(&mut missing, ComparabilityField::Upscaler, &run.upscaler);
    push_if_missing_string(
        &mut missing,
        ComparabilityField::FrameGeneration,
        &run.frame_generation,
    );
    push_if_missing_string(
        &mut missing,
        ComparabilityField::RayTracing,
        &run.ray_tracing,
    );
    push_if_missing_string(&mut missing, ComparabilityField::Scene, &run.scene);
    if run
        .target_fps
        .filter(|value| value.is_finite() && *value > 0.0)
        .is_none()
    {
        missing.push(ComparabilityField::TargetFps);
    }

    missing
}

/// True when every blocking comparability field is filled on this run.
pub fn has_complete_blocking_fields(run: &ComparabilityFields) -> bool {
    missing_blocking_fields(run).is_empty()
}

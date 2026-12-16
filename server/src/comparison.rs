//! Metric comparison rules.
//!
//! A delta is computed only when both values exist and share the same method.
//! A log-measured value and a BuildWatch-reported value are shown side by side
//! with a `method_differs` flag and no delta.

use serde::{Deserialize, Serialize};

use crate::model::{MetricMethod, Tagged};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonOutcome {
    BothMissing,
    OnlyLeft,
    OnlyRight,
    MethodDiffers,
    Delta,
}

/// Result of comparing a left value with a right value. `delta` and
/// `delta_percent` are `right - left` and `(right - left) / left * 100`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValueComparison {
    pub left: Option<f64>,
    pub right: Option<f64>,
    pub left_method: Option<MetricMethod>,
    pub right_method: Option<MetricMethod>,
    pub method_differs: bool,
    pub outcome: ComparisonOutcome,
    pub delta: Option<f64>,
    pub delta_percent: Option<f64>,
}

impl ValueComparison {
    /// True only when a numeric delta was produced.
    pub fn has_delta(&self) -> bool {
        self.outcome == ComparisonOutcome::Delta
    }
}

fn describe(value: Option<&Tagged<f64>>) -> (Option<f64>, Option<MetricMethod>) {
    match value {
        Some(tagged) => (Some(tagged.value), Some(tagged.method)),
        None => (None, None),
    }
}

/// Compare two optional tagged numeric values using the no-cross-method-delta
/// rule. `right - left` is the delta direction.
pub fn compare_tagged_f64(
    left: Option<&Tagged<f64>>,
    right: Option<&Tagged<f64>>,
) -> ValueComparison {
    let (left_value, left_method) = describe(left);
    let (right_value, right_method) = describe(right);

    let (outcome, method_differs, delta, delta_percent) = match (left, right) {
        (None, None) => (ComparisonOutcome::BothMissing, false, None, None),
        (Some(_), None) => (ComparisonOutcome::OnlyLeft, false, None, None),
        (None, Some(_)) => (ComparisonOutcome::OnlyRight, false, None, None),
        (Some(left), Some(right)) if left.method != right.method => {
            (ComparisonOutcome::MethodDiffers, true, None, None)
        }
        (Some(left), Some(right)) => {
            let delta = right.value - left.value;
            let delta_percent = (left.value != 0.0).then(|| delta / left.value * 100.0);
            (ComparisonOutcome::Delta, false, Some(delta), delta_percent)
        }
    };

    ValueComparison {
        left: left_value,
        right: right_value,
        left_method,
        right_method,
        method_differs,
        outcome,
        delta,
        delta_percent,
    }
}

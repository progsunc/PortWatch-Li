//! Small shared types for metrics, scores and evidence.

use serde::{Deserialize, Serialize};

/// How a metric value was obtained. A delta is never computed between two
/// values whose methods differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricMethod {
    /// Computed by PortWatch from a per-frame MangoHud log.
    LogMeasured,
    /// An aggregate value reported by BuildWatch in its benchmark JSON.
    BuildwatchReported,
}

impl MetricMethod {
    pub const fn key(self) -> &'static str {
        match self {
            Self::LogMeasured => "log_measured",
            Self::BuildwatchReported => "buildwatch_reported",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::LogMeasured => "measured from log",
            Self::BuildwatchReported => "reported (BuildWatch)",
        }
    }
}

/// A numeric value tagged with the method that produced it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tagged<T> {
    pub value: T,
    pub method: MetricMethod,
}

impl<T> Tagged<T> {
    pub const fn new(value: T, method: MetricMethod) -> Self {
        Self { value, method }
    }
}

/// The source category of a score leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Computed by PortWatch from the log.
    MeasuredFromLog,
    /// Reported by BuildWatch and carried through without recomputation.
    BuildwatchReported,
    /// Entered manually by the tester.
    RatedByMe,
}

impl Evidence {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MeasuredFromLog => "measured from log",
            Self::BuildwatchReported => "reported (BuildWatch)",
            Self::RatedByMe => "rated by me",
        }
    }

    pub const fn from_metric_method(method: MetricMethod) -> Self {
        match method {
            MetricMethod::LogMeasured => Self::MeasuredFromLog,
            MetricMethod::BuildwatchReported => Self::BuildwatchReported,
        }
    }
}

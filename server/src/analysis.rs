//! Stored analysis document: Phase 1 metrics plus Phase 1 score report.

use serde::{Deserialize, Serialize};

use crate::metrics::RunMetrics;
use crate::scoring::ScoreReport;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredAnalysis {
    pub metrics: RunMetrics,
    pub score: ScoreReport,
}

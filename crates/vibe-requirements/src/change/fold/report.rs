#![deny(unsafe_code)]
//! Read-only fold plan report (PROP-080 section 6).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-PLAN-REPORT");
use super::super::Freshness;

pub const FOLD_PLAN_PROTOCOL: &str = "vibe-fold-plan/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OperationOutcome {
    Apply,
    Applied,
    AlreadyApplied,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PlannedOperation {
    pub id: String,
    pub class: &'static str,
    pub target: String,
    pub parent: Option<String>,
    pub freshness: Freshness,
    pub outcome: OperationOutcome,
    pub code: Option<&'static str>,
    pub base: Option<String>,
    pub current: String,
    pub planned: Option<String>,
    pub renamed_to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WouldDrop {
    pub operation: String,
    pub target: String,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FoldPlan {
    pub protocol: &'static str,
    pub change: String,
    pub freshness: Freshness,
    pub operations: Vec<PlannedOperation>,
    // The shared v1 wire shape is closed; the CLI adds this to its preview.
    #[serde(skip)]
    pub landing_map: crate::change::LandingMap,
    pub would_drop: Vec<WouldDrop>,
    pub diagnostics: Vec<vibe_dialect::Diagnostic>,
}

impl FoldPlan {
    pub fn refused(&self) -> bool {
        self.landing_map.iter().any(|entry| entry.address.is_none())
            || self
                .operations
                .iter()
                .any(|op| op.outcome == OperationOutcome::Refused)
    }
}

//! Decide compatibility only after successful baseline discovery.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use super::{CompatReport, Release, compare};
use crate::PublishError;
use specmark::spec;

/// First publications have no report; a waiver retains the complete comparison.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
pub fn gate(
    candidate: &Release,
    baseline: Option<&Release>,
    allow: bool,
) -> Result<Option<CompatReport>, PublishError> {
    let Some(baseline) = baseline else {
        return Ok(None);
    };
    if baseline.coordinate != candidate.coordinate {
        return Err(PublishError::AnchorBaselineUnavailable);
    }
    let report = compare(candidate, baseline);
    if !allow && report.errors() != 0 {
        return Err(PublishError::AnchorBreaking(Box::new(report)));
    }
    Ok(Some(report))
}

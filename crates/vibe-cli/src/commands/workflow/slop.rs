//! Scan-time inputs, independent of session gate control.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-AUTO-CONTROL");
use vibe_workflow::{
    error::WorkflowErrorCode::InvalidState, model::AutoControlMode, slop::ratchet,
};
pub(super) fn scan(
    project: &vibe_safefs::Project,
    verb: &crate::cli::WorkflowVerb,
    env: fn(&str) -> Option<String>,
) -> super::Result<serde_json::Value> {
    let (flag, baseline, scope) = match verb {
        crate::cli::WorkflowVerb::Slop {
            auto_control,
            baseline,
            scope,
        } => (*auto_control, baseline, scope),
        _ => return Err(InvalidState.into()),
    };
    let mode: Option<AutoControlMode> = match flag {
        Some(m) => Some(m),
        None => env("VIBE_SLOP_AUTO_CONTROL")
            .map(|s| serde_json::from_value(s.into()).map_err(|_| InvalidState))
            .transpose()?,
    };
    Ok(ratchet::scan(
        project,
        scope.as_deref().unwrap_or("."),
        mode,
        baseline.as_deref(),
        env("VIBE_SLOP_REVIEWED_REVISION").as_deref(),
    )?)
}

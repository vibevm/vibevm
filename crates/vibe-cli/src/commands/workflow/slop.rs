//! Reserved telemetry surface: no scan and no synthetic measurement.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE");
pub(super) fn scan() -> super::Result<serde_json::Value> {
    Err(vibe_workflow::error::WorkflowErrorCode::UnsupportedTrack.into())
}

//! Explicit process presentation, independent of the change process selector.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::{Manifest, dialect_rows};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
pub enum ProcessMode {
    #[serde(rename = "vibesdd")]
    VibeSdd,
    Classic,
    #[serde(rename = "openspec")]
    OpenSpec,
    #[serde(rename = "speckit")]
    SpecKit,
}
pub(crate) fn validate(manifest: &Manifest) -> crate::Result<()> {
    let expected = match manifest.project.as_ref().and_then(|p| p.process_mode) {
        Some(ProcessMode::OpenSpec) => "openspec",
        Some(ProcessMode::SpecKit) => "speckit",
        _ => return Ok(()),
    };
    let rows = dialect_rows(manifest);
    if !rows.is_empty() && !rows.iter().any(|(_, d)| d.dialect == expected) {
        return Err(crate::Error::InvalidManifest {
            reason: format!("process_mode = {expected:?} contradicts the declared dialect sources"),
        });
    }
    Ok(())
}

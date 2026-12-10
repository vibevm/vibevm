//! Explicit authority for dialect authored files.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::{Manifest, SourceInterpretation};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
pub enum SourceAnchor {
    #[default]
    Project,
    Target,
}
impl SourceAnchor {
    pub fn is_project(&self) -> bool {
        *self == Self::Project
    }
}
pub(crate) fn validate(manifest: &Manifest) -> crate::Result<()> {
    let rows = manifest
        .project
        .as_ref()
        .and_then(|p| p.sources.as_deref())
        .into_iter()
        .flatten()
        .chain(
            manifest
                .package
                .as_ref()
                .and_then(|p| p.sources.as_deref())
                .into_iter()
                .flatten(),
        );
    for row in rows {
        if row.anchor() == SourceAnchor::Target
            && (manifest.project.is_none() || row.interpretation() != SourceInterpretation::Dialect)
        {
            return Err(crate::Error::InvalidManifest {
                reason: "anchor = \"target\" requires a dialect source on [project]".into(),
            });
        }
    }
    Ok(())
}

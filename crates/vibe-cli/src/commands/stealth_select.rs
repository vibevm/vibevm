//! Select the Vibe node and its independent source checkout once, at the CLI boundary.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use crate::cli::TargetPairArgs;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use vibe_workspace::{SelectedWorkspace, Workspace};

pub(crate) fn selected(path: &Path, pair: &TargetPairArgs) -> Result<SelectedWorkspace> {
    Workspace::discover_selected_with_stealth(
        path,
        pair.vibe_dir.as_deref(),
        pair.source_dir.as_deref(),
    )
    .with_context(|| format!("resolving the selected node at `{}`", path.display()))
}

/// Preserve the original spelling of explicit project paths: spec admission checks each ancestor for redirection.
pub(super) fn spec_root(path: &Path, pair: &TargetPairArgs) -> Result<PathBuf> {
    let selected = selected(path, pair)?;
    if let Some(root) = &pair.vibe_dir {
        return Ok(root.clone());
    }
    if selected.bound_target.is_none() {
        return Ok(pair.source_dir.as_deref().unwrap_or(path).to_owned());
    }
    Ok(selected.selected_root)
}

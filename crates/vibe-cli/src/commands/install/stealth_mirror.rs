//! Resolve out-of-tree installs before preview, remap pinning or application routing uses the path.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use crate::{cli::InstallArgs, output};
use anyhow::Result;
use std::path::Path;
use vibe_workspace::Workspace;

pub(crate) fn prepare_ordinary_answers(
    ctx: &output::Context,
    args: &mut InstallArgs,
) -> Result<()> {
    if !args.global
        && (args.target_pair.vibe_dir.is_some()
            || args.target_pair.source_dir.is_some()
            || !args.path.join("vibe.toml").try_exists()?)
    {
        let selected = crate::commands::stealth_select::selected(&args.path, &args.target_pair)?;
        args.path = selected.selected_root;
        args.target_pair.source_dir = selected.bound_target;
    }
    super::ordinary_answers::prepare(ctx, args)
}

pub(super) fn reconcile(
    run: super::InstallRun,
    root: &Path,
    target: Option<&Path>,
) -> Result<super::InstallRun> {
    if target.is_some()
        && !matches!(run.disposition, super::InstallDisposition::Parked)
        && run.parked.is_none()
    {
        vibe_workspace::install::write_host_mirrors_for_target(&Workspace::load(root)?, target)?;
    }
    Ok(run)
}

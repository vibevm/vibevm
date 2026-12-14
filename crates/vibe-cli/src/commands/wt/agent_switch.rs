//! Resolve a registered worktree without mutating it or the caller’s cwd.
#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use crate::commands::agent::launch::worktree_mods::{
    WorktreeExitStrategy as Strategy, WorktreeMods,
};
use anyhow::{Context as _, Result, ensure};
use std::path::{Path, PathBuf};
use vibe_wt::{
    RepoContext, WtError,
    ops_switch::{SwitchOptions, SwitchReport, run_switch},
};
use vibe_wt::{WtEnv, parse_worktree_porcelain_z, run_git};
pub(crate) fn target_dir(cwd: &Path, selector: Option<&str>) -> Result<PathBuf> {
    if let Some(selector) = selector {
        let list = run_git(cwd, &["worktree", "list", "--porcelain", "-z"], &[], None)?;
        let path = cwd
            .join(selector)
            .canonicalize()
            .ok()
            .map(|p| vibe_wt::strip_verbatim_prefix(&p));
        ensure!(
            list.success,
            "cannot list worktrees: {}",
            String::from_utf8_lossy(&list.stderr)
        );
        let mut matches = parse_worktree_porcelain_z(&list.stdout)
            .into_iter()
            .filter(|w| {
                !w.is_bare
                    && !w.is_prunable
                    && (w.branch.as_deref() == Some(selector) || path.as_ref() == Some(&w.path))
            });
        let selected = matches.next().with_context(|| {
            format!("no registered worktree `{selector}`; run `git worktree list`")
        })?;
        ensure!(
            matches.next().is_none(),
            "ambiguous worktree `{selector}`; pass its absolute path"
        );
        return Ok(selected.path.canonicalize()?);
    }
    let top = run_git(cwd, &["rev-parse", "--show-toplevel"], &[], None)?;
    ensure!(
        top.success,
        "select a Git worktree or use --worktree <branch|path>"
    );
    let line = std::str::from_utf8(&top.stdout)?
        .strip_suffix('\n')
        .context("invalid Git worktree path")?;
    #[cfg(windows)]
    let line = line.strip_suffix('\r').unwrap_or(line);
    Ok(Path::new(line).canonicalize()?)
}

pub(super) fn switch(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    yes: bool,
    base: &str,
    name: Option<&str>,
) -> Result<SwitchReport> {
    for _ in 0..8 {
        let branch = match name {
            Some(s) => s.to_owned(),
            None => vibe_wt::allocate_unique_petname(repo, &repo.list_worktrees()?, 32)?,
        };
        anyhow::ensure!(
            vibe_wt::is_valid_literal_branch_name(&branch),
            "invalid literal branch name"
        );
        let create = if name.is_none() {
            true
        } else {
            let result = repo.git(
                cwd,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{branch}"),
                ],
            )?;
            match result.status_code {
                Some(0) => false,
                Some(1) => true,
                _ => anyhow::bail!("cannot inspect local branch {branch}"),
            }
        };
        let opts = SwitchOptions {
            target: branch.clone(),
            create,
            require_new_branch: create,
            base: create.then(|| base.to_owned()),
            no_cd: true,
            yes,
            ..Default::default()
        };
        match run_switch(cwd, env, &opts) {
            Err(WtError::InvalidBranchName { name: n, reason })
                if name.is_none()
                    && n == branch
                    && reason.starts_with("branch already exists;") =>
            {
                continue;
            }
            Err(WtError::Git { stderr, .. })
                if name.is_none()
                    && stderr.contains(&format!("branch named '{branch}' already exists")) =>
            {
                continue;
            }
            other => return Ok(other?),
        }
    }
    anyhow::bail!("petname creation raced repeatedly; retry the launch")
}

pub(super) fn ensure_unleased_readonly(
    git_common_dir: &Path,
    worktree_path: &Path,
    requesting_agent: &str,
) -> Result<()> {
    if let Some((rec, true)) =
        vibe_wt::lease::inspect_worktree_lease_readonly(git_common_dir, worktree_path)?
    {
        return Err(anyhow::Error::new(WtError::WorktreeLeased {
            worktree: rec.worktree_path.display().to_string(),
            agent: rec.agent,
            pid: rec.pid,
            since: rec.acquired_at_epoch_secs.to_string(),
            remedy: format!(
                "run `vibe agent {requesting_agent} +child` from that worktree instead"
            ),
        }));
    }
    Ok(())
}

pub(crate) fn admit_existing(
    path: &Path,
    is_primary: bool,
    mods: &WorktreeMods,
    interactive: bool,
) -> Result<()> {
    if mods.explicit_strategy {
        ensure!(
            mods.strategy != Strategy::Remove && !mods.force_merge,
            "refusing destructive exit strategy before launch: primary or borrowed worktree {} is not run-owned",
            path.display()
        );
        if mods.strategy == Strategy::Merge {
            ensure!(
                !is_primary,
                "refusing destructive exit strategy before launch: primary worktree {} cannot be merged on exit",
                path.display()
            );
            ensure!(
                interactive,
                "refusing +merge on borrowed worktree {} before launch in non-interactive mode; run interactively to confirm or use +child",
                path.display()
            );
        }
    }
    Ok(())
}

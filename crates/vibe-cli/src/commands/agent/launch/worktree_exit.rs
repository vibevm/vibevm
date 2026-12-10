//! A child may change Git state, but it cannot enlarge the lease acquired by its parent.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::{
    ChildOutcome,
    worktree_mods::{WorktreeExitStrategy as Strategy, WorktreeMods},
};
use crate::output::Context;
use anyhow::{Context as _, Result, ensure};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    time::Duration,
};
use vibe_wt::{
    RepoContext, WtEnv, branch_oid, clear_with_consent, is_branch_integrated_into_oid,
    ops_merge::{MergeOptions, run_merge},
    ops_remove::{RemovalControls, RemoveOptions, run_remove_observed},
};

pub(crate) struct WorktreeLease {
    pub path: PathBuf,
    pub child_family_id: Option<String>,
    pub parent_family_id: Option<String>,
    pub parent_parent_id: Option<String>,
    pub branch: String,
    pub launch_base_branch: String,
    pub launch_base_oid: String,
    pub dir_created: bool,
    pub branch_created: bool,
    pub is_primary: bool,
}
impl WorktreeLease {
    fn owned(&self) -> bool {
        self.dir_created && self.branch_created && !self.is_primary
    }
    pub(crate) fn admit(&self, mods: &WorktreeMods) -> Result<()> {
        ensure!(
            self.owned()
                || !(mods.explicit_strategy
                    && (mods.strategy == Strategy::Remove || mods.force_merge)),
            "refusing destructive exit strategy before launch: primary or borrowed worktree {} is not run-owned",
            self.path.display()
        );
        Ok(())
    }
    pub(crate) fn verify(&self, repo: &RepoContext) -> Result<()> {
        let current = RepoContext::discover(&self.path)?;
        ensure!(
            current.git_common_dir == repo.git_common_dir
                && current.worktree_root.as_ref() == Some(&self.path)
                && repo.list_worktrees()?.iter().any(|w| !w.is_prunable
                    && !w.is_bare
                    && w.path == self.path
                    && w.branch.as_ref() == Some(&self.branch)),
            "worktree path, repository or branch changed during launch"
        );
        if let Some(id) = &self.child_family_id {
            let family = vibe_wt::family::reconcile(&vibe_wt::family::FamilyStore::new(
                &repo.git_common_dir,
            ))?;
            let child = family.nodes.get(id).context("child identity changed")?;
            ensure!(
                std::path::Path::new(&child.path) == self.path
                    && child.branch.as_ref() == Some(&self.branch),
                "child checkout changed"
            );
            ensure!(
                child.parent_id == self.parent_family_id,
                "child parent changed"
            );
            let parent = self
                .parent_family_id
                .as_ref()
                .and_then(|id| family.nodes.get(id))
                .context("parent no longer live")?;
            ensure!(
                parent.branch.as_ref() == Some(&self.launch_base_branch)
                    && parent.parent_id == self.parent_parent_id,
                "parent branch or parent edge changed"
            );
            ensure!(
                std::path::Path::new(&parent.path).is_dir(),
                "parent checkout unavailable"
            );
            ensure!(
                !family
                    .nodes
                    .values()
                    .any(|n| n.parent_id.as_ref() == Some(id)),
                "worktree has living children"
            );
        }
        Ok(())
    }
    fn dirty(&self, repo: &RepoContext) -> Result<bool> {
        let o = repo.git(
            &self.path,
            &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        )?;
        ensure!(o.success, "cannot inspect worktree status");
        Ok(!o.stdout.is_empty())
    }
    fn remove(
        &self,
        repo: &RepoContext,
        env: &WtEnv,
        yes: bool,
        force: bool,
        integrated: bool,
    ) -> Result<()> {
        ensure!(self.owned(), "refusing removal of a borrowed worktree");
        self.verify(repo)?;
        ensure!(
            force || integrated,
            "branch is not integrated into pinned base; worktree retained"
        );
        let recovery = (!integrated)
            .then(|| branch_oid(repo, &self.branch))
            .transpose()?;
        let controls = RemovalControls {
            kill_holders: false,
            reap: false,
            wait: Duration::ZERO,
            strict_locks: false,
        };
        let report = run_remove_observed(
            &repo.git_common_dir,
            env,
            &RemoveOptions {
                reparent: false,
                recursive: false,
                target: Some(self.path.to_str().context("non-UTF8 worktree path")?.into()),
                force,
                force_delete: false,
                keep_branch: recovery.is_some(),
                foreground: true,
                no_cd: true,
                yes,
                is_tty: false,
            },
            Some(controls),
            Some(&crate::commands::wt::cleanup_removed),
        )?;
        if let Some(oid) = recovery {
            eprintln!("Recovery branch: {} at {oid}", self.branch);
        }
        if let Some(backup) = report.backup_ref {
            eprintln!("Worktree backup: {backup}");
        }
        Ok(())
    }
    fn merge(
        &self,
        repo: &RepoContext,
        env: &WtEnv,
        yes: bool,
        force: bool,
        asked: bool,
    ) -> Result<()> {
        self.verify(repo)?;
        ensure!(
            self.owned() || (asked && !force && !self.is_primary),
            "explicit merge requires a run-owned worktree; worktree retained"
        );
        ensure!(
            self.branch != self.launch_base_branch,
            "source and target are the same branch"
        );
        let base = branch_oid(repo, &self.launch_base_branch)?;
        ensure!(
            force || base == self.launch_base_oid,
            "launch base moved; worktree retained"
        );
        let diverged =
            !vibe_wt::is_branch_integrated_into(repo, &self.launch_base_branch, &self.branch)?;
        let dirty = self.dirty(repo)?;
        ensure!(
            force || !(dirty || diverged),
            "plain merge needs a clean fast-forward; worktree retained"
        );
        clear_with_consent(repo, &self.path, Duration::ZERO, false, false, false)?;
        let report = run_merge(
            &self.path,
            env,
            &MergeOptions {
                target: Some(self.launch_base_branch.clone()),
                keep: true,
                expected_target_oid: (!force).then(|| self.launch_base_oid.clone()),
                squash: force && (dirty || diverged),
                rebase: force && diverged,
                yes,
                ..Default::default()
            },
        )?;
        if let Some(backup) = report.backup_ref {
            eprintln!("Merge backup: {backup}");
        }
        if self.owned() {
            let cleanup = || {
                self.verify(repo)?;
                let integrated =
                    is_branch_integrated_into_oid(repo, &self.branch, &report.new_target_oid)?;
                self.remove(repo, env, yes, false, integrated)
            };
            cleanup().with_context(|| format!("merged / retained: {}", self.path.display()))?;
        }
        Ok(())
    }
}

pub(crate) fn finish(
    ctx: &Context,
    repo: &RepoContext,
    env: &WtEnv,
    yes: bool,
    lease: &WorktreeLease,
    mods: &WorktreeMods,
    child: ChildOutcome,
) -> Result<i32> {
    let interactive = !ctx.is_quiet()
        && !ctx.is_unattended()
        && !ctx.is_json()
        && io::stdin().is_terminal()
        && io::stderr().is_terminal();
    let mut strategy = mods.strategy;
    if child.interrupted || (child.code != 0 && !mods.force_remove) {
        strategy = Strategy::Keep;
    }
    if strategy != Strategy::Keep
        && let Err(e) = lease.verify(repo)
    {
        eprintln!("Worktree retained: {e:#}");
        strategy = Strategy::Keep;
    }
    if strategy == Strategy::Ask {
        strategy = Strategy::Keep;
        if interactive {
            let mut options = vec![("Keep", Strategy::Keep)];
            if !lease.is_primary
                && lease.branch != lease.launch_base_branch
                && !lease.dirty(repo)?
                && branch_oid(repo, &lease.launch_base_branch)? == lease.launch_base_oid
                && vibe_wt::is_branch_integrated_into(
                    repo,
                    &lease.launch_base_branch,
                    &lease.branch,
                )?
            {
                options.push(("Merge", Strategy::Merge));
            }
            if lease.owned() {
                options.push(("Remove", Strategy::Remove));
            }
            let names = options.iter().map(|(name, _)| name).collect::<Vec<_>>();
            if let Some(i) =
                dialoguer::Select::with_theme(&dialoguer::theme::ColorfulTheme::default())
                    .with_prompt("After agent exit")
                    .items(&names)
                    .default(0)
                    .interact_opt()?
            {
                strategy = options[i].1;
            }
        }
    }
    match strategy {
        Strategy::Ask | Strategy::Keep => {
            if mods.strategy != Strategy::Keep || child.interrupted {
                eprintln!(
                    "Worktree retained: {} (review with vwt merge or vwt remove)",
                    lease.path.display()
                );
            }
        }
        Strategy::Merge => lease.merge(
            repo,
            env,
            yes,
            mods.force_merge,
            mods.strategy == Strategy::Ask,
        )?,
        Strategy::Remove => {
            let integrated =
                is_branch_integrated_into_oid(repo, &lease.branch, &lease.launch_base_oid)?;
            lease.remove(repo, env, yes, mods.force_remove, integrated)?;
        }
    }
    Ok(child.code)
}

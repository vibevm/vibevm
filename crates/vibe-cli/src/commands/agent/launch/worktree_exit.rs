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
    path::{Path, PathBuf},
    time::Duration,
};
use vibe_wt::{
    RepoContext, WtEnv, branch_oid, clear_with_consent, is_branch_integrated_into_oid,
    ops_merge::{MergeOptions, run_merge},
    ops_remove::{RemovalControls, RemoveOptions, run_remove_observed},
};

pub(crate) fn is_interactive_session(ctx: &Context) -> bool {
    !ctx.is_quiet()
        && !ctx.is_unattended()
        && !ctx.is_json()
        && !ctx.is_plain()
        && io::stdin().is_terminal()
        && io::stderr().is_terminal()
}

pub(crate) fn is_primary_worktree_entry(repo_is_bare: bool, repo_root: &Path, path: &Path) -> bool {
    (!repo_is_bare && path == repo_root)
        || std::fs::symlink_metadata(path.join(".git")).is_ok_and(|m| m.is_dir())
}

pub(crate) fn is_primary_worktree_readonly(common_dir: &Path, target: &Path) -> Result<bool> {
    use vibe_wt::canonicalize_with_parents;
    let common_str = common_dir.to_string_lossy().into_owned();
    let bare_out = vibe_wt::run_git(
        common_dir,
        &[
            "--no-optional-locks",
            "--git-dir",
            &common_str,
            "config",
            "--bool",
            "core.bare",
        ],
        &[],
        None,
    )?;
    let is_bare = bare_out.success && bare_out.stdout_trimmed() == "true";
    let dir_name = common_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let is_hidden_bare = is_bare && dir_name.starts_with(".");
    let repo_root = if is_hidden_bare || dir_name == ".git" {
        common_dir
            .parent()
            .map(canonicalize_with_parents)
            .unwrap_or_else(|| canonicalize_with_parents(common_dir))
    } else {
        canonicalize_with_parents(common_dir)
    };
    let canon_target = canonicalize_with_parents(target);
    Ok(is_primary_worktree_entry(
        is_bare,
        &repo_root,
        &canon_target,
    ))
}

#[cfg(test)]
#[test]
fn bare_linked_worktree_at_index_zero_is_not_primary() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let bare_root = tmp.path();
    let linked_at_index_zero = bare_root.join("linked");
    std::fs::create_dir(&linked_at_index_zero)?;
    std::fs::write(
        linked_at_index_zero.join(".git"),
        "gitdir: ../.bare/worktrees/linked",
    )?;
    assert!(!is_primary_worktree_entry(
        true,
        bare_root,
        &linked_at_index_zero
    ));
    let primary = bare_root.join("primary");
    std::fs::create_dir_all(primary.join(".git"))?;
    assert!(is_primary_worktree_entry(false, &primary, &primary));
    Ok(())
}

pub(crate) struct WorktreeLease {
    pub root_pin: vibe_safefs::Project,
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
    pub(crate) fn owned(&self) -> bool {
        self.dir_created && self.branch_created && !self.is_primary
    }
    pub(crate) fn admit(&self, mods: &WorktreeMods, interactive: bool) -> Result<()> {
        if self.owned() {
            return Ok(());
        }
        crate::commands::wt::agent::admit_existing(&self.path, self.is_primary, mods, interactive)
    }
    pub(crate) fn verify(&self, repo: &RepoContext) -> Result<()> {
        ensure!(
            vibe_safefs::Project::open(&self.path)?.root_identity()?
                == self.root_pin.root_identity()?,
            "worktree directory identity changed during launch"
        );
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
        interactive: bool,
    ) -> Result<()> {
        self.verify(repo)?;
        ensure!(
            !self.is_primary && (self.owned() || !force),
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
        let head = branch_oid(repo, &self.branch)?;
        if !self.owned() && !asked {
            use std::io::Write;
            ensure!(
                interactive,
                "borrowed worktree merge requires interactive confirmation; worktree retained"
            );
            let short_base = &base[..base.len().min(7)];
            let short_head = &head[..head.len().min(7)];
            eprint!(
                "Merge borrowed worktree `{}` ({}) -> `{}` ({short_base}..{short_head}) and keep folder? [y/N] ",
                self.branch,
                self.path.display(),
                self.launch_base_branch
            );
            io::stderr().flush()?;
            let mut answer = String::new();
            io::stdin().read_line(&mut answer)?;
            if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                eprintln!(
                    "Worktree retained: {} (borrowed merge declined)",
                    self.path.display()
                );
                return Ok(());
            }
            self.verify(repo)?;
            ensure!(
                branch_oid(repo, &self.launch_base_branch)? == self.launch_base_oid,
                "launch base moved; worktree retained"
            );
            ensure!(
                branch_oid(repo, &self.branch)? == head,
                "borrowed worktree HEAD moved during confirmation; worktree retained"
            );
            ensure!(
                !self.dirty(repo)?,
                "borrowed worktree became dirty during confirmation; worktree retained"
            );
            ensure!(
                vibe_wt::is_branch_integrated_into(repo, &self.launch_base_branch, &self.branch)?,
                "borrowed worktree diverged during confirmation; worktree retained"
            );
        }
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
        } else {
            eprintln!(
                "Merged `{}` into `{}`; borrowed worktree retained: {}",
                self.branch,
                self.launch_base_branch,
                self.path.display()
            );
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
    active_agent_lease: vibe_wt::lease::ActiveAgentLease,
    fanout: Option<&crate::commands::wt::agent::agent_fanout::LaunchedFanoutContext>,
) -> Result<i32> {
    use crate::commands::wt::agent::agent_fanout::{
        HeldSessionGuard, default_cleanup, persist_terminal,
    };
    use vibe_wt::ops_inspect::{
        AgentFanoutState as S, UnchangedVerdict as V, evaluate_unchanged_for_autoclean,
    };
    let mut session_guard = HeldSessionGuard::Agent(active_agent_lease);
    let mut ledger_finalized = false;
    let result: Result<i32> = (|| {
        let mut precomputed_changed_reason = None;
        let mut force_keep_after_cleanup_err = false;
        if child.code == 0
            && !child.interrupted
            && !mods.explicit_strategy
            && lease.owned()
            && let Some(code) = default_cleanup(
                ctx,
                repo,
                env,
                lease,
                yes,
                fanout,
                &mut session_guard,
                &mut ledger_finalized,
                &mut precomputed_changed_reason,
                &mut force_keep_after_cleanup_err,
            )?
        {
            return Ok(code);
        }
        let interactive = is_interactive_session(ctx);
        let mut strategy = mods.strategy;
        let mut effective_choice_made = mods.explicit_strategy && strategy != Strategy::Ask;
        if child.interrupted
            || (child.code != 0 && !(mods.force_remove && strategy == Strategy::Remove))
        {
            if strategy != Strategy::Keep {
                effective_choice_made = false;
            }
            strategy = Strategy::Keep;
        }
        if let Err(e) = lease.verify(repo) {
            effective_choice_made = false;
            if strategy != Strategy::Keep {
                let clean = crate::commands::wt::sanitize_wt_anyhow(e);
                eprintln!("Worktree retained: {clean}");
            }
            strategy = Strategy::Keep;
        }
        if force_keep_after_cleanup_err {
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
                    && lease.verify(repo).is_ok()
                {
                    effective_choice_made = true;
                    strategy = options[i].1;
                }
            }
        }
        if lease.owned() && effective_choice_made && lease.verify(repo).is_ok() {
            vibe_wt::lifetime::mark_agent_exit_choice_recorded(&repo.git_common_dir, &lease.path)?;
        }
        let verdict = if fanout.is_some()
            && !child.interrupted
            && child.code == 0
            && precomputed_changed_reason.is_none()
        {
            fanout.and_then(|f| {
                evaluate_unchanged_for_autoclean(
                    repo,
                    env,
                    &f.baseline,
                    lease.child_family_id.as_deref(),
                )
                .ok()
            })
        } else {
            None
        };
        let (state, detail) = if child.interrupted || child.code != 0 {
            (
                S::Interrupted,
                Some(format!(
                    "child exited with code {} (interrupted: {})",
                    child.code, child.interrupted
                )),
            )
        } else {
            (
                S::Changed,
                match strategy {
                    Strategy::Keep | Strategy::Ask => {
                        precomputed_changed_reason.or_else(|| match &verdict {
                            Some(V::Changed { reason }) => Some(reason.clone()),
                            _ => Some("retained by explicit strategy without file changes".into()),
                        })
                    }
                    Strategy::Merge => Some("merging on exit".into()),
                    Strategy::Remove => Some("removing on exit".into()),
                },
            )
        };
        debug_assert!(session_guard.is_held());
        persist_terminal(repo, fanout, &mut ledger_finalized, state, detail);
        session_guard.release();
        match strategy {
            Strategy::Ask | Strategy::Keep => {
                if mods.strategy != Strategy::Keep || child.interrupted {
                    eprintln!(
                        "Worktree retained{}: {} (review with vwt merge or vwt remove)",
                        if child.interrupted {
                            " (run interrupted)"
                        } else {
                            ""
                        },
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
                interactive,
            )?,
            Strategy::Remove => {
                let integrated =
                    is_branch_integrated_into_oid(repo, &lease.branch, &lease.launch_base_oid)?;
                if let Err(e) = lease.remove(repo, env, yes, mods.force_remove, integrated) {
                    persist_terminal(
                        repo,
                        fanout,
                        &mut ledger_finalized,
                        S::Changed,
                        Some(format!("explicit remove retained: {e:#}")),
                    );
                    return Err(e);
                }
                if matches!(verdict, Some(V::Unchanged)) {
                    persist_terminal(
                        repo,
                        fanout,
                        &mut ledger_finalized,
                        S::UnchangedRemoved,
                        Some("removed unchanged worktree".into()),
                    );
                }
            }
        }
        Ok(child.code)
    })();
    if let Err(e) = &result
        && !ledger_finalized
    {
        persist_terminal(
            repo,
            fanout,
            &mut ledger_finalized,
            if child.interrupted || child.code != 0 {
                S::Interrupted
            } else {
                S::Changed
            },
            Some(format!("exit handler error: {e:#}")),
        );
    }
    session_guard.release();
    result
}

// A child which exits abnormally can leave the controlling terminal in raw mode.
pub(crate) struct TerminalState(Option<String>);
impl TerminalState {
    pub(crate) fn capture() -> Result<Self> {
        #[cfg(unix)]
        if io::stdin().is_terminal() {
            let o = std::process::Command::new("stty")
                .arg("-g")
                .stdin(std::process::Stdio::inherit())
                .output()?;
            ensure!(o.status.success(), "cannot capture terminal state");
            return Ok(Self(Some(String::from_utf8(o.stdout)?.trim().to_owned())));
        }
        Ok(Self(None))
    }
    pub(crate) fn restore(self) -> Result<()> {
        if let Some(mode) = self.0 {
            ensure!(
                std::process::Command::new("stty")
                    .arg(mode)
                    .status()?
                    .success(),
                "cannot restore terminal state"
            );
        }
        Ok(())
    }
}

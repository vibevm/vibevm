//! Launch registration and terminal publication while session ownership is held.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::WorktreeLease;
use crate::output::Context;
use anyhow::Result;
use std::path::{Path, PathBuf};
use vibe_wt::{
    RepoContext, WtEnv,
    lease::{ActiveAgentLease, MutationLeaseGuard},
    ops_inspect::*,
};

pub(crate) struct LaunchedFanoutContext {
    pub run_id: String,
    pub parent_worktree_path: PathBuf,
    pub baseline: AgentLaunchBaseline,
}
pub(crate) fn register_post_hydration_launch(
    repo: &RepoContext,
    donor: &Path,
    owned_env: &WtEnv,
    agent_name: &str,
    lease: &WorktreeLease,
    active_agent_lease: &ActiveAgentLease,
) -> Result<Option<LaunchedFanoutContext>> {
    let parent = vibe_wt::canonicalize_with_parents(donor);
    let child = vibe_wt::canonicalize_with_parents(&lease.path);
    if child == parent {
        return Ok(None);
    }
    let run_id = vibe_wt::ops_journal::next_op_id();
    let baseline = capture_agent_launch_baseline(
        repo,
        owned_env,
        &run_id,
        lease.owned(),
        &child,
        &lease.branch,
    )?;
    record_agent_fanout_start(
        &repo.git_common_dir,
        AgentFanoutRecord {
            run_id: run_id.clone(),
            agent: agent_name.into(),
            parent_worktree_path: parent.clone(),
            child_worktree_path: child,
            child_branch: lease.branch.clone(),
            child_place_id: lease.child_family_id.clone(),
            owned_by_run: lease.owned(),
            launcher_pid: std::process::id(),
            lease_proof_sha256: hash_lease_owner_proof(active_agent_lease.owner_proof()),
            state: AgentFanoutState::Running,
            started_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            finished_at_ms: None,
            detail: None,
        },
    )?;
    Ok(Some(LaunchedFanoutContext {
        run_id,
        parent_worktree_path: parent,
        baseline,
    }))
}
pub(crate) fn mark_fanout_interrupted_if_some(
    repo: &RepoContext,
    fanout: Option<&LaunchedFanoutContext>,
    detail: impl Into<String>,
) {
    if let Some(f) = fanout {
        let _ = finish_agent_fanout_run(
            &repo.git_common_dir,
            &f.parent_worktree_path,
            &f.run_id,
            AgentFanoutState::Interrupted,
            Some(detail.into()),
        );
    }
}
pub(crate) enum HeldSessionGuard {
    Agent(ActiveAgentLease),
    HandedOff(MutationLeaseGuard),
    Released,
}
impl HeldSessionGuard {
    pub(crate) fn release(&mut self) {
        *self = Self::Released;
    }
    pub(crate) fn is_held(&self) -> bool {
        !matches!(self, Self::Released)
    }
}
pub(crate) fn persist_terminal(
    repo: &RepoContext,
    fanout: Option<&LaunchedFanoutContext>,
    finalized: &mut bool,
    state: AgentFanoutState,
    detail: Option<String>,
) {
    if let Some(f) = fanout {
        for attempt in 0..2 {
            match finish_agent_fanout_run(
                &repo.git_common_dir,
                &f.parent_worktree_path,
                &f.run_id,
                state,
                detail.clone(),
            ) {
                Ok(()) => {
                    *finalized = true;
                    return;
                }
                Err(e) if attempt == 1 => eprintln!(
                    "Warning: failed to update fan-out ledger for run `{}`: {e}",
                    f.run_id
                ),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn default_cleanup(
    ctx: &Context,
    repo: &RepoContext,
    env: &WtEnv,
    lease: &WorktreeLease,
    yes: bool,
    fanout: Option<&LaunchedFanoutContext>,
    guard: &mut HeldSessionGuard,
    finalized: &mut bool,
    reason: &mut Option<String>,
    force_keep: &mut bool,
) -> Result<Option<i32>> {
    let Some(f) = fanout else {
        return Ok(None);
    };
    if lease.verify(repo).is_err() {
        return Ok(None);
    }
    match evaluate_unchanged_for_autoclean(repo, env, &f.baseline, lease.child_family_id.as_deref())
    {
        Ok(UnchangedVerdict::Changed { reason: r }) => {
            *reason = Some(r);
            return Ok(None);
        }
        Err(e) => {
            *reason = Some(format!("baseline check failed: {e}"));
            return Ok(None);
        }
        Ok(UnchangedVerdict::Unchanged) => {}
    }
    if let HeldSessionGuard::Agent(al) = guard {
        let mg = al.try_handoff_to_mutation_guard(&repo.git_common_dir)?;
        *guard = HeldSessionGuard::HandedOff(mg);
    }
    let HeldSessionGuard::HandedOff(held) = guard else {
        anyhow::bail!("missing cleanup guard");
    };
    let result = run_remove_unchanged_autoclean(
        repo,
        env,
        held,
        &f.baseline,
        lease.child_family_id.as_deref(),
        yes,
        Some(&crate::commands::wt::cleanup_removed),
    );
    use AgentFanoutState as S;
    use AutocleanRemoveOutcome as O;
    match result {
        Ok(O::Removed(_)) => {
            persist_terminal(repo, fanout, finalized, S::UnchangedRemoved, None);
            guard.release();
            if !ctx.is_quiet() {
                eprintln!(
                    "Auto-cleaned unchanged agent worktree {} (branch {})",
                    lease.path.display(),
                    lease.branch
                );
            }
            Ok(Some(0))
        }
        Ok(O::RemovedWithPostError { detail }) => {
            persist_terminal(
                repo,
                fanout,
                finalized,
                S::UnchangedRemoved,
                Some(format!("removed with post-remove error: {detail}")),
            );
            guard.release();
            eprintln!(
                "Auto-cleaned unchanged agent worktree {} (branch {}); post-remove error: {detail}",
                lease.path.display(),
                lease.branch
            );
            anyhow::bail!(
                "post-remove error after auto-cleaning {}: {detail}",
                lease.path.display()
            )
        }
        Ok(O::RetainedChanged { reason: r }) => {
            *reason = Some(r);
            Ok(None)
        }
        Ok(O::RetainedPreStageError { detail }) => {
            eprintln!("Worktree retained: {detail}");
            *reason = Some(format!("auto-clean aborted before removal: {detail}"));
            *force_keep = true;
            Ok(None)
        }
        Ok(O::PartialRemoval { detail }) => {
            persist_terminal(
                repo,
                fanout,
                finalized,
                S::Interrupted,
                Some(format!(
                    "partial auto-clean failure (inspect with `vwt doctor` or `vwt trash list`): {detail}"
                )),
            );
            guard.release();
            eprintln!(
                "Auto-clean left partial removal state for {} (inspect with `vwt doctor` or `vwt trash list`): {detail}",
                lease.path.display()
            );
            anyhow::bail!(
                "partial auto-clean failure for {}: {detail}",
                lease.path.display()
            )
        }
        Err(e) => {
            let clean = crate::commands::wt::sanitize_wt_anyhow(e.into());
            if !lease.path.exists() {
                persist_terminal(
                    repo,
                    fanout,
                    finalized,
                    S::Interrupted,
                    Some(format!("partial auto-clean failure: {clean}")),
                );
                guard.release();
                return Err(clean);
            }
            eprintln!("Worktree retained: {clean}");
            *reason = Some(format!("auto-clean aborted: {clean}"));
            *force_keep = true;
            Ok(None)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::*;
    use std::fs;
    use vibe_wt::lifetime::{LifetimePolicy::Merged, get_worktree_lifetime_readonly};
    #[test]
    fn pre_and_post_hydration_child_protected_hydration_and_parent_oid_propagation() -> Result<()> {
        for case in ["before", "after", "child", "advanced"] {
            let tmp = tempfile::tempdir()?;
            let donor = tmp.path().canonicalize()?.join("repo");
            fs::create_dir(&donor)?;
            let git = |args: &[&str]| -> Result<()> {
                ensure!(run_git(&donor, args, &[], None)?.success, "git {args:?}");
                Ok(())
            };
            git(&["init", "-qb", "main"])?;
            git(&["config", "user.name", "T"])?;
            git(&["config", "user.email", "t@e.st"])?;
            git(&["commit", "--allow-empty", "-qm", "base"])?;
            let repo = RepoContext::discover(&donor)?;
            let common = &repo.git_common_dir;
            let sampled = vibe_wt::branch_oid(&repo, "main")?;
            git(&["commit", "--allow-empty", "-qm", "advance"])?;
            let child = matches!(case, "child" | "advanced");
            let opts = SwitchOptions {
                target: case.into(),
                child,
                create: true,
                no_cd: true,
                no_stash: child,
                defer_family_publish: child,
                ..Default::default()
            };
            let r = run_switch(&donor, &WtEnv::empty(), &opts)?;
            let p = vibe_wt::strip_verbatim_prefix(&r.target_path);
            let policy = || get_worktree_lifetime_readonly(common, &p).map(|r| r.unwrap().policy);
            let replace = || {
                let old = tmp.path().join("old");
                fs::rename(&p, &old).unwrap();
                fs::create_dir(&p).unwrap();
                fs::copy(old.join(".git"), p.join(".git")).unwrap();
            };
            let (base, oid, root_pin) = if let Some(op) = &r.pending_op_id {
                let result = publish_deferred_child(&repo, &donor, &r, op, || {
                    if case == "child" {
                        replace()
                    }
                });
                if case == "child" {
                    assert!(
                        result
                            .err()
                            .unwrap()
                            .to_string()
                            .contains("before child hydration")
                    );
                    vibe_wt::mark_pending_child_partial(&repo, op)?;
                    let doc = vibe_wt::family::FamilyStore::new(common).read()?;
                    assert_eq!(
                        doc.pending[op].phase,
                        vibe_wt::family::PendingPhase::Partial
                    );
                    assert_eq!(fs::read_dir(&p)?.count(), 1);
                    assert_eq!(policy()?, Merged);
                    continue;
                }
                let (_, base, oid, _, pin) = result?;
                (base, oid, pin)
            } else {
                (
                    "main".into(),
                    sampled.clone(),
                    vibe_safefs::Project::open(&p)?,
                )
            };
            let lease = WorktreeLease {
                path: p.clone(),
                root_pin,
                branch: case.into(),
                launch_base_branch: base,
                launch_base_oid: oid,
                dir_created: true,
                branch_created: true,
                is_primary: false,
                child_family_id: None,
                parent_family_id: None,
                parent_parent_id: None,
            };
            if child {
                assert_eq!(Some(lease.launch_base_oid.clone()), r.parent_oid);
                assert_ne!(lease.launch_base_oid, sampled);
                assert_eq!(Some(lease.launch_base_branch), r.parent_branch);
                continue;
            }
            let _guard =
                vibe_wt::lease::acquire_agent_session_lease(common, &p, Some(case), "probe")?;
            if case == "before" {
                replace();
            }
            let error = verify_hydrate_and_record_owned_lifetime(&repo, &donor, &lease, 1, || {
                assert_eq!(case, "after");
                replace();
            })
            .unwrap_err();
            assert!(error.to_string().contains("directory identity changed"));
            assert_eq!(fs::read_dir(&p)?.count(), 1);
            assert_eq!(policy()?, Merged);
        }
        Ok(())
    }
}

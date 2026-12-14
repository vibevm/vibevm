//! Worktree-scoped cancellation with verified completion.
#![deny(unsafe_code)]
use super::{TICK, ledger, observed};
use crate::{
    error::{WtError, WtResult},
    git::canonicalize_with_parents,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    path::Path,
    time::{Duration, Instant},
};

/// Outcomes for runs active when cancellation began.
/// ```
/// assert!(vibe_wt::hooks::CancelWorktreeHooksReport::default().cancelled.is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct CancelWorktreeHooksReport {
    pub cancelled: Vec<String>,
    pub completed_before_cancel: Vec<String>,
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "hooks".into(),
        reason: reason.into(),
    }
}
fn present(common: &Path) -> WtResult<bool> {
    for (name, dir) in [
        ("vwt", true),
        ("vwt/hooks", true),
        ("vwt/hooks/index.json", false),
    ] {
        let path = common.join(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(WtError::io(&path, e)),
            Ok(m)
                if vibe_reflink::is_symlink_or_junction(&m)
                    || if dir { !m.is_dir() } else { !m.is_file() } =>
            {
                return Err(invalid(format!(
                    "unexpected hook ledger entry `{}`",
                    path.display()
                )));
            }
            Ok(_) => (),
        }
    }
    Ok(true)
}
fn checked(h: &Path, id: &str, wt: &Path) -> WtResult<ledger::Status> {
    let st = observed(h, id)?;
    if canonicalize_with_parents(Path::new(&st.worktree)) != wt {
        return Err(invalid(format!(
            "background hook run `{id}` belongs to another worktree"
        )));
    }
    if st.terminal() && !ledger::is_verified_reaped_terminal(&st) {
        return Err(invalid(format!(
            "background hook run `{id}` ended in unverified state `{}`; verify processes exited and clear via clear_unverified_hook_run",
            st.state
        )));
    }
    Ok(st)
}
/// Request cancellation for a checkout and wait for evidence of child cleanup.
/// ```
/// let _ = vibe_wt::hooks::cancel_worktree_hooks;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn cancel_worktree_hooks(
    common: &Path,
    worktree_root: &Path,
    wait_timeout: Duration,
) -> WtResult<CancelWorktreeHooksReport> {
    let mut report = CancelWorktreeHooksReport::default();
    if !present(common)? {
        return Ok(report);
    }
    let h = ledger::root(common)?;
    let canon_wt = canonicalize_with_parents(worktree_root);
    let snap = ledger::snapshot(&h)?;
    let mut ids = BTreeSet::new();
    let mut was_active = BTreeSet::new();
    for (key, row) in snap["worktrees"]
        .as_object()
        .ok_or_else(|| invalid("missing hook worktrees"))?
    {
        if canonicalize_with_parents(Path::new(key)) != canon_wt {
            continue;
        }
        for id in row["active"]
            .as_array()
            .ok_or_else(|| invalid("missing active runs"))?
        {
            was_active.insert(id.as_str().ok_or_else(|| invalid("invalid active run"))?);
        }
        if let Some(id) = row["latest"].as_str().filter(|s| !s.is_empty()) {
            ids.insert(id);
        }
    }
    ids.extend(was_active.iter().copied());
    let mut signaled = Vec::new();
    for id in ids {
        let st = checked(&h, id, &canon_wt)?;
        if st.terminal() {
            if was_active.contains(id) {
                report.completed_before_cancel.push(id.into());
            }
        } else {
            let d = ledger::directory_for(&h, id)?;
            ledger::open(&d.join("cancel"), true)?;
            signaled.push(id);
        }
    }
    let deadline = Instant::now()
        .checked_add(wait_timeout)
        .ok_or_else(|| invalid("invalid cancellation timeout"))?;
    for id in signaled {
        loop {
            let st = checked(&h, id, &canon_wt)?;
            if st.terminal() {
                if st.state == "cancelled" {
                    report.cancelled.push(id.into());
                } else {
                    report.completed_before_cancel.push(id.into());
                }
                break;
            }
            if Instant::now() >= deadline {
                return Err(invalid(format!(
                    "timed out waiting for background hook run `{id}` to stop"
                )));
            }
            std::thread::sleep(TICK.min(deadline.saturating_duration_since(Instant::now())));
        }
    }
    Ok(report)
}
/// Acknowledge an unverified run only after independently confirming process exit.
/// ```
/// let _ = vibe_wt::hooks::clear_unverified_hook_run;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn clear_unverified_hook_run(common: &Path, run_id: &str) -> WtResult<()> {
    let h = ledger::root(common)?;
    let _ = observed(&h, run_id)?;
    ledger::acknowledge_unverified_run(&h, run_id)
}

#[cfg(test)]
pub(super) fn fixture(
    root: &Path,
) -> (
    super::ApprovedHookPlan,
    super::HookContext,
    std::path::PathBuf,
) {
    use crate::{
        config::{ApprovalsStore, HooksConfig},
        git::RepoContext,
        hooks::{HookContext, HookPhase, HookPlan},
    };
    assert!(
        std::process::Command::new("git")
            .arg("init")
            .arg(root)
            .status()
            .unwrap()
            .success()
    );
    let repo = RepoContext::discover(root).unwrap();
    let common = repo.git_common_dir;
    let mut cfg = HooksConfig::default();
    cfg.post_init.push("git --version".into());
    let plan = HookPlan::from_hooks(common.to_string_lossy(), &cfg, &[HookPhase::PostInit])
        .approve(&ApprovalsStore::default(), true, false)
        .unwrap();
    let ctx = HookContext {
        repo: repo.repo_name,
        repo_root: repo.repo_root,
        worktree_path: repo.worktree_root.unwrap(),
        branch: "main".into(),
        target_branch: None,
        slot: None,
        port_offset: None,
    };
    (plan, ctx, common)
}

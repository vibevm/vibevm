#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{
    git::remote_exec::RemoteExecOptions,
    ops_journal::{self as log, GitClientUndoPayload},
    ops_promote::journal,
};
use commit_diff::{check_obstructions, commit_oid};
use history_ops::attachment;
use remote_ops::{network, refresh, remote_name, remote_operation};

/// How to integrate the pinned upstream tip.
/// ```
/// use vibe_wt::git_client::PullMode;
/// assert_eq!(PullMode::default(),PullMode::Merge);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullMode {
    /// Preserve local commits.
    #[default]
    Merge,
    /// Replay local commits.
    Rebase,
}
impl PullMode {
    fn kind(self) -> ConflictOpKind {
        match self {
            Self::Merge => ConflictOpKind::Merge,
            Self::Rebase => ConflictOpKind::Rebase,
        }
    }
}
/// Select pull strategy and network policy.
/// ```
/// let _ = vibe_wt::git_client::PullOptions::default();
/// ```
#[derive(Clone, Debug, Default)]
pub struct PullOptions {
    pub remote: Option<String>,
    pub mode: PullMode,
    pub offline: bool,
    pub dry_run: bool,
    pub exec: RemoteExecOptions,
}
/// Local integration outcome; a halted pull can be continued or aborted.
/// ```
/// use vibe_wt::git_client::PullReport;
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullReport {
    pub branch: String,
    pub remote: String,
    pub remote_ref: String,
    pub mode: PullMode,
    pub before_oid: String,
    pub after_oid: String,
    pub op_id: String,
    pub backup_ref: Option<String>,
    pub fast_forward: bool,
    pub already_up_to_date: bool,
    pub halted_conflict: bool,
    pub conflict_paths: Vec<String>,
    pub remote_observation_refreshed: bool,
    pub dry_run: bool,
}

const SESSION: &str = "pending-pull-op";
#[derive(Serialize, Deserialize, PartialEq)]
enum PullPhase {
    Running,
    HaltedConflict,
    Publishing,
}
#[derive(Serialize, Deserialize)]
pub(super) struct PendingPullOp {
    op_id: String,
    backup_ref: String,
    worktree_path: PathBuf,
    shelf_id: Option<String>,
    branch: String,
    before_oid: String,
    target_oid: String,
    after_oid: Option<String>,
    mode: PullMode,
    remote_ref: String,
    pub(super) kind: ConflictOpKind,
    phase: PullPhase,
}
fn exclusive(c: &Path) -> WtResult<()> {
    if log::read_pending_interactive_rebase_gc_guard_readonly(c)?.is_some()
        || log::read_pending_history_op_gc_guard_readonly(c)?.is_some()
        || log::read_pending_subtree_own_gc_guard_readonly(c)?.is_some()
        || log::read_reset_undo(c)?.is_some()
        || log::read_optional(c, "vwt/subtree-own-session.json", 16 * 1024 * 1024)?.is_some()
    {
        return Err(invalid("another operation in progress"));
    }
    Ok(())
}
fn idle(set: &ConflictSet) -> bool {
    set.in_progress.is_none() && set.other_in_progress_op.is_none() && set.entries.is_empty()
}
fn clean(r: &RepoContext, p: &Path) -> WtResult<()> {
    if !git(r, p, &["status", "--porcelain", "-uno"])?.is_empty() {
        return Err(invalid("clean tracked files required"));
    }
    Ok(())
}
impl PendingPullOp {
    fn save(&self, c: &Path) -> WtResult<()> {
        journal::json(&c.join("vwt/pending-pull-op.json"), self)
    }
    fn verify(&self, r: &RepoContext, p: &Path, set: &ConflictSet) -> WtResult<()> {
        exclusive(&r.git_common_dir)?;
        if self.worktree_path != p
            || self.kind != self.mode.kind()
            || self.shelf_id.is_some()
            || !self.backup_ref.starts_with("refs/vwt/backup/")
            || commit_oid(r, p, &self.backup_ref)? != self.before_oid
            || set.other_in_progress_op.is_some()
            || (!idle(set) && set.in_progress != Some(self.kind))
        {
            return Err(invalid("pending pull ownership mismatch"));
        }
        let attached = attachment(r, p)?;
        if set.in_progress == Some(ConflictOpKind::Rebase) {
            let admin = crate::ops_remove::gates::resolve_worktree_git_dir(r, p)?;
            let dir = if admin.join("rebase-merge").is_dir() {
                "rebase-merge"
            } else {
                "rebase-apply"
            };
            for (file, expected) in [
                ("head-name", &self.branch),
                ("orig-head", &self.before_oid),
                ("onto", &self.target_oid),
            ] {
                let path = admin.join(dir).join(file);
                if std::fs::read_to_string(&path)
                    .map_err(|e| WtError::io(&path, e))?
                    .trim()
                    != expected
                {
                    return Err(invalid("rebase does not belong to pull"));
                }
            }
            if attached.is_some() || commit_oid(r, p, &self.branch)? != self.before_oid {
                return Err(invalid(
                    "expected detached rebase and unchanged local branch",
                ));
            }
        } else if attached.as_ref() != Some(&self.branch) {
            return Err(invalid("pull branch changed"));
        }
        if set.in_progress == Some(ConflictOpKind::Merge)
            && (commit_oid(r, p, "MERGE_HEAD")? != self.target_oid
                || commit_oid(r, p, "HEAD")? != self.before_oid)
        {
            return Err(invalid("merge does not belong to pull"));
        }
        Ok(())
    }
    pub(super) fn load(
        r: &RepoContext,
        p: &Path,
        set: &ConflictSet,
        acquire: bool,
    ) -> WtResult<Option<Self>> {
        let c = &r.git_common_dir;
        let pending: Option<Self> = log::read_session(c, SESSION)?;
        if let Some(m) = &pending {
            m.verify(r, p, set)?;
            if !acquire
                || (!idle(set)
                    && (m.phase == PullPhase::Publishing
                        || m.after_oid.is_some()
                        || m.recorded(c)?))
            {
                return Err(invalid("incompatible pending pull"));
            }
        }
        Ok(pending)
    }
    fn payload(&self) -> WtResult<GitClientUndoPayload> {
        Ok(GitClientUndoPayload::Pull {
            before_oid: self.before_oid.clone(),
            after_oid: self
                .after_oid
                .clone()
                .ok_or_else(|| invalid("missing pull result"))?,
            branch: Some(self.branch.clone()),
            worktree_path: self.worktree_path.clone(),
            backup_ref: self.backup_ref.clone(),
            strategy: match self.mode {
                PullMode::Merge => "merge",
                PullMode::Rebase => "rebase",
            }
            .into(),
            remote_ref: self.remote_ref.clone(),
        })
    }
    fn recorded(&self, c: &Path) -> WtResult<bool> {
        if let Some(e) = log::list_entries(c)?.iter().find(|e| e.op_id == self.op_id) {
            if e.verb != log::JournalVerb::Pull
                || e.git_client_payload.as_ref() != Some(&self.payload()?)
            {
                return Err(invalid("pull journal mismatch"));
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn finish_publish(&self, r: &RepoContext) -> WtResult<()> {
        let c = &r.git_common_dir;
        let recorded = self.recorded(c)?;
        if self.phase != PullPhase::Publishing
            || self.after_oid.as_ref() != Some(&commit_oid(r, &self.worktree_path, "HEAD")?)
        {
            return Err(invalid("pull result not proven"));
        }
        refresh(r)?;
        super::reanchor::refresh_checkout(&self.worktree_path)?;
        if !recorded {
            let strategy = match self.mode {
                PullMode::Merge => "merge",
                PullMode::Rebase => "rebase",
            };
            let short_ref = self
                .remote_ref
                .strip_prefix("refs/remotes/")
                .unwrap_or(&self.remote_ref);
            let short_branch = self
                .branch
                .strip_prefix("refs/heads/")
                .unwrap_or(&self.branch);
            let before = &self.before_oid[..7.min(self.before_oid.len())];
            log::record_git_client_journal(
                c,
                self.op_id.clone(),
                self.payload()?,
                format!("pull ({strategy}) of {short_ref} into {short_branch} (back to {before})"),
            )?;
        }
        log::clear_session(c, SESSION)
    }
    pub(super) fn check_abort(&self, r: &RepoContext, p: &Path) -> WtResult<()> {
        check_obstructions(r, p, &self.before_oid)
    }
    fn clear_rollback(&self, r: &RepoContext, p: &Path) -> WtResult<()> {
        if commit_oid(r, p, "HEAD")? != self.before_oid
            || self.after_oid.is_some()
            || self.recorded(&r.git_common_dir)?
        {
            return Err(invalid("cannot prove pull rollback"));
        }
        clean(r, p)?;
        log::clear_session(&r.git_common_dir, SESSION)
    }
    pub(super) fn recover(&self, r: &RepoContext, p: &Path, continuing: bool) -> WtResult<()> {
        if self.recorded(&r.git_common_dir)? || self.phase == PullPhase::Publishing {
            if !continuing {
                return Err(invalid(
                    "completed pull: continue publication then use vwt undo",
                ));
            }
            return self.finish_publish(r);
        }
        if self.phase == PullPhase::Running {
            return self.clear_rollback(r, p);
        }
        Err(invalid("pull no longer matches Git operation"))
    }
    pub(super) fn transition(
        &mut self,
        r: &RepoContext,
        p: &Path,
        set: &ConflictSet,
        continuing: bool,
        success: bool,
    ) -> WtResult<()> {
        self.verify(r, p, set)?;
        if !idle(set) {
            if !set.entries.is_empty() {
                self.phase = PullPhase::HaltedConflict;
                self.save(&r.git_common_dir)?;
            }
            if success && (!continuing || set.entries.is_empty()) {
                return Err(invalid("Git operation still active"));
            }
            return Ok(());
        }
        if !success {
            return Ok(());
        }
        if !continuing {
            return self.clear_rollback(r, p);
        }
        let after = commit_oid(r, p, "HEAD")?;
        r.git_checked(
            p,
            &["merge-base", "--is-ancestor", &self.target_oid, &after],
        )?;
        self.phase = PullPhase::Publishing;
        self.after_oid = Some(after);
        self.save(&r.git_common_dir)?;
        self.finish_publish(r)
    }
}
fn fetch_target(
    r: &RepoContext,
    p: &Path,
    h: &PullReport,
    upstream: &str,
    exec: &RemoteExecOptions,
) -> WtResult<String> {
    let tmp = format!("refs/vwt/tmp-fetch/{}", h.op_id);
    let spec = format!("+refs/heads/{upstream}:{tmp}");
    let result = network(
        r,
        p,
        &["fetch", "--no-recurse-submodules", "--", &h.remote, &spec],
        exec,
    )
    .and_then(|_| {
        let oid = commit_oid(r, p, &tmp)?;
        r.git_checked(p, &["update-ref", &h.remote_ref, &oid])?;
        Ok(oid)
    });
    r.git_checked(p, &["update-ref", "-d", &tmp])?;
    let target = result?;
    refresh(r)?;
    Ok(target)
}
/// Fetch to a private ref and integrate its exact commit under the worktree lease.
/// ```
/// use vibe_wt::git_client::pull_remote;
/// ```
pub fn pull_remote(path: &Path, o: &PullOptions) -> WtResult<PullReport> {
    remote_operation(path, "pull", o.dry_run, o.offline, || {
        let r = &RepoContext::discover(path)?;
        let c = &r.git_common_dir;
        let p = &root(r)?;
        let _lock = (!o.dry_run)
            .then(|| history_ops::session_lock(c))
            .transpose()?;
        let _lease = (!o.dry_run)
            .then(|| crate::lease::acquire_mutation_lease_guard(c, p, "retry pull"))
            .transpose()?;
        exclusive(c)?;
        if log::read_pending_pull_op_gc_guard_readonly(c)?.is_some()
            || !idle(&ConflictSet::inspect(r, p)?)
        {
            return Err(invalid("another operation in progress"));
        }
        let full = attachment(r, p)?.ok_or_else(|| invalid("attached branch required"))?;
        let branch = full
            .strip_prefix("refs/heads/")
            .ok_or_else(|| invalid("invalid branch"))?
            .to_owned();
        let before = commit_oid(r, p, "HEAD")?;
        clean(r, p)?;
        let (remote, _) = remote_name(r, p, Some(&branch), o.remote.as_deref())?;
        let merge = optional_git(
            r,
            p,
            &["config", "--get-all", &format!("branch.{branch}.merge")],
        )?
        .unwrap_or_else(|| full.clone());
        let upstream = merge
            .strip_prefix("refs/heads/")
            .ok_or_else(|| invalid("expected upstream branch"))?;
        let remote_ref = format!("refs/remotes/{remote}/{upstream}");
        r.git_checked(p, &["check-ref-format", &remote_ref])?;
        let mut h = PullReport {
            branch,
            remote,
            remote_ref,
            mode: o.mode,
            before_oid: before.clone(),
            after_oid: before.clone(),
            op_id: log::next_op_id(),
            backup_ref: None,
            fast_forward: false,
            already_up_to_date: false,
            halted_conflict: false,
            conflict_paths: vec![],
            remote_observation_refreshed: false,
            dry_run: o.dry_run,
        };
        if o.dry_run {
            return Ok(h);
        }
        let _scope = log::writers::InFlightBackupScope::enter(c)?;
        let target = fetch_target(r, p, &h, upstream, &o.exec)?;
        h.remote_observation_refreshed = true;
        if attachment(r, p)?.as_ref() != Some(&full)
            || commit_oid(r, p, "HEAD")? != before
            || !idle(&ConflictSet::inspect(r, p)?)
        {
            return Err(invalid("local state changed during fetch"));
        }
        clean(r, p)?;
        let ancestor = r.git(p, &["merge-base", "--is-ancestor", &target, &before])?;
        if ancestor.success {
            h.already_up_to_date = true;
            return Ok(h);
        }
        if ancestor.status_code != Some(1) {
            return Err(invalid("cannot compare upstream"));
        }
        check_obstructions(r, p, &target)?;
        let backup = log::backup_refs::create_unified_backup_ref_at_common(c, &full, &before)?;
        h.backup_ref = Some(backup.clone());
        let mut m = PendingPullOp {
            op_id: h.op_id.clone(),
            backup_ref: backup,
            worktree_path: p.clone(),
            shelf_id: None,
            branch: full,
            before_oid: before,
            target_oid: target.clone(),
            after_oid: None,
            mode: o.mode,
            remote_ref: h.remote_ref.clone(),
            kind: o.mode.kind(),
            phase: PullPhase::Running,
        };
        m.save(c)?;
        crate::local_history::hooks::before_worktree_mutation(
            c,
            p,
            &crate::WtEnv::empty(),
            Some(&h.op_id),
            crate::local_history::HistoryReason::Pull,
            Some("pull"),
        );
        let result = match o.mode {
            PullMode::Merge => git(r, p, &["merge", "--no-edit", &target]),
            PullMode::Rebase => git(r, p, &["rebase", &target]),
        };
        let set = ConflictSet::inspect(r, p)?;
        m.transition(r, p, &set, true, result.is_ok())?;
        if let Err(err) = result {
            if m.phase != PullPhase::HaltedConflict {
                if !idle(&set) {
                    m.check_abort(r, p)?;
                    let command = match m.mode {
                        PullMode::Merge => "merge",
                        PullMode::Rebase => "rebase",
                    };
                    git(r, p, &[command, "--abort"])?;
                    let after = ConflictSet::inspect(r, p)?;
                    m.verify(r, p, &after)?;
                    if !idle(&after) {
                        return Err(invalid("pull abort incomplete"));
                    }
                }
                m.clear_rollback(r, p)?;
                return Err(err);
            }
            h.halted_conflict = true;
            h.conflict_paths = set.entries.into_iter().map(|e| e.rel_path).collect();
        } else if let Some(after) = m.after_oid {
            h.fast_forward = after == target;
            h.after_oid = after;
        }
        Ok(h)
    })
}

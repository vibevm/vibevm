#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{
    git::canonicalize_with_parents as canonical,
    ops_journal::{self as log, GitClientUndoPayload as Payload},
    ops_promote::journal,
    shelf::{ShelfRestoreOutcome, ShelfStore},
};
use commit_diff::{check_obstructions, commit_oid, reset_evidence};

/// Which local layers to replace when moving HEAD.
/// ```
/// assert_ne!(vibe_wt::git_client::ResetMode::Hard,vibe_wt::git_client::ResetMode::Mixed);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResetMode {
    /// Move HEAD only.
    Soft,
    /// Also reset the index.
    Mixed,
    /// Replace tracked files after saving dirty layers.
    Hard,
}
/// Result or preview of a local history edit.
/// ```
/// let _:Option<vibe_wt::git_client::HistoryOpReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryOpReport {
    /// Durable operation identifier.
    pub op_id: String,
    /// Git command.
    pub verb: String,
    /// Full branch ref, absent for detached HEAD.
    pub branch: Option<String>,
    /// Original HEAD.
    pub before_oid: String,
    /// Result, or current HEAD for a paused sequence.
    pub after_oid: String,
    /// Protected original tip.
    pub backup_ref: Option<String>,
    /// Saved dirty layers.
    pub shelf_id: Option<String>,
    /// Affected family children.
    pub aligned_children: Vec<String>,
    /// Remote evidence for dropped commits.
    pub pushed_refs: Vec<String>,
    /// Git is waiting for conflict resolution.
    pub halted_conflict: bool,
    /// No mutation was requested.
    pub dry_run: bool,
}
/// Apply commits in the given order.
/// ```
/// let _ = vibe_wt::git_client::cherry_pick_commits;
/// ```
pub fn cherry_pick_commits(
    worktree_root: &Path,
    oids: &[String],
    dry_run: bool,
) -> WtResult<HistoryOpReport> {
    run(worktree_root, "cherry-pick", oids, None, false, dry_run)
}
/// Revert commits in the given order without opening an editor.
/// ```
/// let _ = vibe_wt::git_client::revert_commits;
/// ```
pub fn revert_commits(
    worktree_root: &Path,
    oids: &[String],
    dry_run: bool,
) -> WtResult<HistoryOpReport> {
    run(worktree_root, "revert", oids, None, false, dry_run)
}
/// Move the current tip, requiring consent for dropped published commits.
/// ```
/// let _ = vibe_wt::git_client::reset_branch;
/// ```
pub fn reset_branch(
    worktree_root: &Path,
    target_oid: &str,
    mode: ResetMode,
    allow_pushed: bool,
    dry_run: bool,
) -> WtResult<HistoryOpReport> {
    run(
        worktree_root,
        "reset",
        &[target_oid.into()],
        Some(mode),
        allow_pushed,
        dry_run,
    )
}
pub(super) fn session_lock(c: &Path) -> WtResult<std::fs::File> {
    journal::dir(&c.join("vwt"))?;
    journal::lock(&c.join("vwt/interactive-rebase.lock"))
}
pub(crate) fn attachment(r: &RepoContext, p: &Path) -> WtResult<Option<String>> {
    let out = r.git(p, &["--no-optional-locks", "symbolic-ref", "-q", "HEAD"])?;
    if !out.success && out.status_code != Some(1) {
        return Err(invalid("cannot determine branch"));
    }
    let branch = out.success.then(|| out.stdout_trimmed());
    if let Some(b) = branch.as_deref()
        && let Some(w) = r.list_worktrees()?.into_iter().find(|w| {
            canonical(&w.path) != canonical(p)
                && w.branch.as_deref() == Some(crate::family::display_branch_name(b))
        })
    {
        let path = canonical(&w.path);
        let place = crate::family::FamilyStore::new(&r.git_common_dir)
            .read()
            .ok()
            .and_then(|doc| {
                doc.places
                    .values()
                    .find(|v| canonical(Path::new(&v.path)) == path)
                    .map(|v| v.id.clone())
            })
            .unwrap_or_else(|| {
                if r.git_common_dir
                    .parent()
                    .is_some_and(|p| canonical(p) == path)
                {
                    "wt0".into()
                } else {
                    w.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }
            });
        let branch = crate::family::display_branch_name(b);
        return Err(WtError::SafetyGate {
            gate: "sibling-worktree".into(),
            path: w.path,
            reason: format!("branch={branch} place={place}"),
        });
    }
    Ok(branch)
}
fn run(
    path: &Path,
    verb: &str,
    oids: &[String],
    mode: Option<ResetMode>,
    allow: bool,
    dry: bool,
) -> WtResult<HistoryOpReport> {
    let execute = || {
        let r = &RepoContext::discover(path)?;
        let c = &r.git_common_dir;
        let p = &root(r)?;
        let _lock = (!dry).then(|| session_lock(c)).transpose()?;
        let _lease = (!dry)
            .then(|| crate::lease::acquire_mutation_lease_guard(c, p, "retry history operation"))
            .transpose()?;
        let _scope = (!dry)
            .then(|| log::writers::InFlightBackupScope::enter(c))
            .transpose()?;
        let set = ConflictSet::inspect(r, p)?;
        if set.in_progress.is_some()
            || set.other_in_progress_op.is_some()
            || !set.entries.is_empty()
            || log::read_pending_interactive_rebase_gc_guard_readonly(c)?.is_some()
            || log::read_pending_history_op_gc_guard_readonly(c)?.is_some()
            || log::read_pending_pull_op_gc_guard_readonly(c)?.is_some()
            || log::read_pending_subtree_own_gc_guard_readonly(c)?.is_some()
            || log::read_reset_undo(c)?.is_some()
            || log::read_optional(c, "vwt/subtree-own-session.json", 16 * 1024 * 1024)?.is_some()
        {
            return Err(invalid("another operation in progress"));
        }
        let branch = attachment(r, p)?;
        let before_oid = commit_oid(r, p, "HEAD")?;
        if oids.is_empty() {
            return Err(invalid("expected at least one commit"));
        }
        let ids = oids
            .iter()
            .map(|s| commit_oid(r, p, s))
            .collect::<WtResult<Vec<_>>>()?;
        let mut h = HistoryOpReport {
            op_id: log::next_op_id(),
            verb: verb.into(),
            branch,
            after_oid: before_oid.clone(),
            before_oid,
            backup_ref: None,
            shelf_id: None,
            aligned_children: vec![],
            pushed_refs: vec![],
            halted_conflict: false,
            dry_run: dry,
        };
        if let Some(mode) = mode {
            h.after_oid = ids[0].clone();
            reset_evidence(r, p, &mut h)?;
            if !dry && !allow && !h.pushed_refs.is_empty() {
                return Err(invalid("reset drops pushed commits"));
            }
            if mode == ResetMode::Hard {
                check_obstructions(r, p, &h.after_oid)?;
            }
        } else if !git(r, p, &["status", "--porcelain", "-uno"])?.is_empty() {
            return Err(invalid("clean tracked files required"));
        }
        if dry {
            return Ok(h);
        }
        let backup = log::backup_refs::create_unified_backup_ref_at_common(
            c,
            h.branch.as_deref().unwrap_or("HEAD"),
            &h.before_oid,
        )?;
        h.backup_ref = Some(backup.clone());
        if let Some(mode) = mode {
            reset(r, p, &mut h, mode, backup)?;
            super::reanchor::refresh_checkout(p)?;
        } else {
            sequence(r, p, &mut h, ids, backup)?;
        }
        Ok(h)
    };
    if dry {
        crate::git::audit::without_preview_writes(execute)
    } else {
        execute()
    }
}
#[derive(Serialize, Deserialize)]
pub(super) struct PendingHistoryOp {
    op_id: String,
    verb: String,
    #[serde(default)]
    summary: Option<String>,
    branch: Option<String>,
    worktree_path: PathBuf,
    before_oid: String,
    backup_ref: String,
    pub(super) kind: ConflictOpKind,
}
fn sequence(
    r: &RepoContext,
    p: &Path,
    h: &mut HistoryOpReport,
    ids: Vec<String>,
    backup_ref: String,
) -> WtResult<()> {
    let c = &r.git_common_dir;
    let revert = h.verb == "revert";
    let target = if ids.len() == 1 {
        ids[0][..7].to_owned()
    } else {
        format!("{} commits", ids.len())
    };
    let branch = crate::family::display_branch_name(h.branch.as_deref().unwrap_or("HEAD"));
    let prep = if revert { "on" } else { "onto" };
    let pending = PendingHistoryOp {
        summary: Some(format!("{} of {target} {prep} {branch}", h.verb)),
        op_id: h.op_id.clone(),
        verb: h.verb.clone(),
        branch: h.branch.clone(),
        worktree_path: p.into(),
        before_oid: h.before_oid.clone(),
        backup_ref,
        kind: if revert {
            ConflictOpKind::Revert
        } else {
            ConflictOpKind::CherryPick
        },
    };
    journal::json(&c.join("vwt/pending-history-op.json"), &pending)?;
    let mut args = vec![h.verb.as_str()];
    if revert {
        args.push("--no-edit");
    }
    args.extend(ids.iter().map(String::as_str));
    crate::local_history::hooks::before_worktree_mutation(
        c,
        p,
        &crate::WtEnv::empty(),
        Some(&h.op_id),
        crate::local_history::HistoryReason::BeforeMerge,
        Some(&h.verb),
    );
    let result = git(r, p, &args);
    h.after_oid = commit_oid(r, p, "HEAD")?;
    if let Err(e) = result {
        let set = ConflictSet::inspect(r, p)?;
        if set.in_progress == Some(pending.kind) && !set.entries.is_empty() {
            h.halted_conflict = true;
            return Ok(());
        }
        let _ = git(r, p, &[&h.verb, "--abort"]);
        pending.finish(r, p, false)?;
        return Err(e);
    }
    pending.finish(r, p, true)
}
impl PendingHistoryOp {
    pub(super) fn load(r: &RepoContext, p: &Path) -> WtResult<Option<Self>> {
        let c = &r.git_common_dir;
        if let Some(g) = log::read_pending_interactive_rebase_gc_guard_readonly(c)?
            && g.worktree_path
                .is_none_or(|w| canonical(&w) == canonical(p))
        {
            return Err(invalid(
                "interactive rebase in progress; use interactive rebase continue or abort",
            ));
        }
        let m: Option<Self> = log::read_session(c, "pending-history-op")?;
        if let Some(m) = &m
            && (canonical(&m.worktree_path) != canonical(p)
                || attachment(r, p)? != m.branch
                || !matches!(
                    (m.verb.as_str(), m.kind),
                    ("cherry-pick", ConflictOpKind::CherryPick)
                        | ("revert", ConflictOpKind::Revert)
                )
                || commit_oid(r, p, &m.backup_ref)? != m.before_oid)
        {
            return Err(invalid("pending history operation mismatch"));
        }
        Ok(m)
    }
    pub(super) fn finish(self, r: &RepoContext, p: &Path, complete: bool) -> WtResult<()> {
        let c = &r.git_common_dir;
        let Self {
            op_id,
            verb,
            summary,
            branch,
            worktree_path,
            before_oid,
            backup_ref,
            kind,
        } = self;
        let after_oid = commit_oid(r, p, "HEAD")?;
        if complete {
            CommitFamilySnapshot::capture(c, p, &[])?.publish(c, &after_oid, branch.as_deref())?;
            let payload = if kind == ConflictOpKind::Revert {
                Payload::Revert {
                    before_oid,
                    after_oid,
                    branch,
                    worktree_path,
                    backup_ref,
                }
            } else {
                Payload::CherryPick {
                    before_oid,
                    after_oid,
                    branch,
                    worktree_path,
                    backup_ref,
                }
            };
            if let Some(e) = log::list_entries(c)?.iter().find(|e| e.op_id == op_id) {
                if e.git_client_payload.as_ref() != Some(&payload) {
                    return Err(invalid("history journal mismatch"));
                }
            } else {
                log::record_git_client_journal(c, op_id, payload, summary.unwrap_or(verb))?;
            }
        } else if after_oid != before_oid
            || !git(r, p, &["status", "--porcelain", "-uno"])?.is_empty()
        {
            check_obstructions(r, p, &before_oid)?;
            crate::local_history::hooks::before_worktree_mutation(
                c,
                p,
                &crate::WtEnv::empty(),
                Some(&op_id),
                crate::local_history::HistoryReason::BeforeRollback,
                Some("abort reset"),
            );
            git(r, p, &["reset", "--hard", &before_oid])?;
        }
        log::clear_session(c, "pending-history-op")
    }
}
fn reset(
    r: &RepoContext,
    p: &Path,
    h: &mut HistoryOpReport,
    mode: ResetMode,
    backup_ref: String,
) -> WtResult<()> {
    let c = &r.git_common_dir;
    let family = CommitFamilySnapshot::capture(c, p, &h.aligned_children)?;
    let store = ShelfStore::new(c);
    let prior_index_tree = (mode == ResetMode::Mixed)
        .then(|| r.git_checked(p, &["write-tree"]))
        .transpose()?;
    let branch = h.branch.as_deref();
    if mode == ResetMode::Hard {
        h.shelf_id = store
            .shelve_worktree(r, p, branch.unwrap_or("HEAD"), None, false)?
            .map(|m| m.shelf_id);
    }
    let name = format!("{mode:?}").to_lowercase();
    if mode != ResetMode::Soft {
        crate::local_history::hooks::before_worktree_mutation(
            c,
            p,
            &crate::WtEnv::empty(),
            Some(&h.op_id),
            crate::local_history::HistoryReason::BeforeRollback,
            Some(&format!("reset --{name}")),
        );
    }
    git(r, p, &["reset", &format!("--{name}"), &h.after_oid])?;
    let payload = Payload::Reset {
        before_oid: h.before_oid.clone(),
        after_oid: h.after_oid.clone(),
        branch: h.branch.clone(),
        worktree_path: p.into(),
        backup_ref,
        mode: name,
        shelf_id: h.shelf_id.clone(),
        prior_index_tree: prior_index_tree.clone(),
    };
    let label = crate::family::display_branch_name(branch.unwrap_or("HEAD"));
    let summary = format!("reset of {label} (back to {})", &h.before_oid[..7]);
    if let Err(e) = family
        .publish(c, &h.after_oid, branch)
        .and_then(|_| log::record_git_client_journal(c, h.op_id.clone(), payload, summary))
    {
        let retire = log::retire_compensated_entry(c, &h.op_id);
        let revert = family.change(c, None);
        let restore = (|| -> WtResult<()> {
            if mode == ResetMode::Hard {
                check_obstructions(r, p, &h.before_oid)?;
            }
            git(
                r,
                p,
                &[
                    "update-ref",
                    branch.unwrap_or("HEAD"),
                    &h.before_oid,
                    &h.after_oid,
                ],
            )?;
            if let Some(t) = &prior_index_tree {
                git(r, p, &["read-tree", t])?;
            }
            if mode == ResetMode::Hard {
                git(r, p, &["reset", "--hard", &h.before_oid])?;
                if let Some(id) = &h.shelf_id
                    && !matches!(
                        store.unshelve_for_reset_undo(r, p, id, false)?,
                        ShelfRestoreOutcome::Applied { .. }
                    )
                {
                    return Err(invalid("shelf restoration conflict"));
                }
            }
            Ok(())
        })();
        if retire.is_err() || revert.is_err() || restore.is_err() {
            let dir = c.join("vwt/recovery");
            journal::dir(&dir)?;
            let failures = format!("{retire:?} {revert:?} {restore:?}");
            journal::json(
                &dir.join(format!("history-{}.json", h.op_id)),
                &serde_json::json!({"report":h,"family":family,"prior_index_tree":prior_index_tree,"failures":failures}),
            )?;
            return Err(invalid(format!("{e}; compensation failed: {failures}")));
        }
        if let Some(id) = &h.shelf_id {
            store.drop_shelf(r, id)?;
        }
        return Err(e);
    }
    Ok(())
}

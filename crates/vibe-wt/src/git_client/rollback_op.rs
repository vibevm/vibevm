#![deny(unsafe_code)]
//! Reversible rollback with a retained recovery payload at every failure boundary.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{ChangeKind, ChangeTree, SelectionSet, patch_synth, root};
use crate::{
    RepoContext, WtEnv, WtError, WtResult, git::audit::without_preview_writes, ops_journal::*,
    ops_trash,
};
use serde::Serialize;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
#[cfg(windows)]
use std::os::windows::fs::symlink_file as symlink;
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// Preview without publishing recovery metadata.
/// ```
/// assert!(!vibe_wt::git_client::SelectiveRollbackOptions::default().dry_run);
/// ```
#[derive(Debug, Clone, Default)]
pub struct SelectiveRollbackOptions {
    pub dry_run: bool,
}
/// Published recovery identifiers and selected paths.
/// ```
/// let _: Option<vibe_wt::git_client::SelectiveRollbackReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectiveRollbackReport {
    pub rollback_id: Option<String>,
    pub op_id: Option<String>,
    pub rolled_back_paths: Vec<String>,
    pub partial_paths: Vec<String>,
    pub dry_run: bool,
}
/// Deterministic transaction boundaries for recovery witnesses.
/// ```
/// let _ = vibe_wt::git_client::RollbackFailpoint::None;
/// ```
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RollbackFailpoint {
    None,
    AfterWorktreeBeforeJournal,
    AfterJournalBeforeRename,
    AfterRenameBeforeSync,
    FailJournalRetirement,
}
fn bad(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "rollback".into(),
        reason: reason.to_string(),
    }
}
fn recovery(id: &str, op: &str, reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "rollback_recovery_required".into(),
        reason: format!(
            "rollback_id={id}, op_id={op}: {}; recover with vwt undo or restore_rollback_snapshot",
            reason.to_string()
        ),
    }
}
fn command(p: &Path, index: Option<&Path>, args: &[&str]) -> WtResult<Vec<u8>> {
    super::commit_op::command(p, index, args)
}
fn unmerged(p: &Path) -> WtResult<()> {
    if !command(p, None, &["ls-files", "--unmerged", "-z"])?.is_empty() {
        return Err(bad("unmerged index"));
    }
    Ok(())
}
fn leaf(root: &Path, rel: &str) -> WtResult<PathBuf> {
    if rel.contains(':') {
        return Err(bad("unsafe relative rollback path"));
    }
    let p = super::safe_path(root, rel).map_err(bad)?;
    if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
        return Err(bad("directory leaf"));
    }
    Ok(p)
}
enum State {
    Absent,
    File(Vec<u8>, bool),
    Link(String),
}
struct Target {
    state: State,
    before: Option<Vec<u8>>,
    index: Option<(String, String)>,
}
fn head(p: &Path, rel: &str, index_only: bool) -> WtResult<Target> {
    let raw = command(p, None, &["ls-tree", "-z", "HEAD", "--", rel])?;
    if raw.is_empty() {
        return Ok(Target {
            before: None,
            state: State::Absent,
            index: None,
        });
    }
    let row = std::str::from_utf8(&raw).map_err(bad)?;
    let (header, name) = row
        .trim_end_matches('\0')
        .split_once('\t')
        .ok_or_else(|| bad("tree entry"))?;
    let fields = header.split_whitespace().collect::<Vec<_>>();
    if name != rel || fields.len() != 3 || fields[1] != "blob" {
        return Err(bad("rollback requires a blob leaf"));
    }
    let bytes = if index_only {
        Vec::new()
    } else {
        command(p, None, &["cat-file", "blob", fields[2]])?
    };
    let state = match fields[0] {
        "100644" => State::File(bytes, false),
        "100755" => State::File(bytes, true),
        "120000" => State::Link(String::from_utf8(bytes).map_err(bad)?),
        _ => return Err(bad("unsupported tree mode")),
    };
    Ok(Target {
        before: None,
        state,
        index: Some((fields[0].into(), fields[2].into())),
    })
}
fn prepare(
    repo: &RepoContext,
    p: &Path,
    paths: &[String],
    selection: &SelectionSet,
) -> WtResult<(BTreeMap<String, Target>, Vec<String>)> {
    unmerged(p)?;
    let tree = ChangeTree::inspect(repo, p)?;
    let mut targets = BTreeMap::new();
    let mut partial = Vec::new();
    for path in paths {
        let file = leaf(p, path)?;
        let e = tree
            .entries
            .iter()
            .find(|e| e.rel_path == *path)
            .ok_or_else(|| bad(format!("not a changed leaf: {path}")))?;
        if e.is_submodule {
            return Err(bad("submodule rollback is unsupported"));
        }
        let selected = selection
            .hunk_selections()
            .get(path)
            .filter(|hs| !hs.is_empty());
        let mut target = head(p, path, selected.is_some())?;
        if let Some(hs) = selected {
            if e.is_symlink
                || matches!(e.kind, ChangeKind::Untracked | ChangeKind::Deleted)
                || [e.old_mode, e.new_mode]
                    .iter()
                    .any(|m| matches!(m, Some(0o120000 | 0o160000)))
            {
                return Err(bad("partial rollback requires a tracked regular text file"));
            }
            let (a, b, hunks) =
                patch_synth::inspect_raw_hunks(repo, p, Some("HEAD"), e.old_path.as_deref(), path)?;
            if a.contains(&0) || b.contains(&0) {
                return Err(bad("partial rollback refuses binary content"));
            }
            let m = fs::symlink_metadata(&file).map_err(|e| WtError::io(&file, e))?;
            if !m.is_file() || m.is_symlink() {
                return Err(bad("partial rollback requires a regular file"));
            }
            #[cfg(unix)]
            let executable = m.permissions().mode() & 0o111 != 0;
            #[cfg(not(unix))]
            let executable = e.new_mode == Some(0o100755);
            target.state = State::File(
                patch_synth::synthesize_reverted_bytes(&a, &b, &hunks, hs)?,
                executable,
            );
            target.before = Some(b);
            partial.push(path.clone());
        }
        targets.insert(path.clone(), target);
        if let Some(old) = &e.old_path {
            leaf(p, old)?;
            targets.insert(old.clone(), head(p, old, false)?);
        }
    }
    Ok((targets, partial))
}
fn apply(p: &Path, rel: &str, state: &State) -> WtResult<()> {
    let dest = leaf(p, rel)?;
    let parent = dest.parent().ok_or_else(|| bad("missing parent"))?;
    for dir in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(dir).map_err(|e| WtError::io(dir, e))?
            }
            Err(e) => return Err(WtError::io(dir, e)),
            Ok(_) => {
                ops_trash::dir_identity_nofollow(dir)?;
            }
        }
    }
    let identity = ops_trash::dir_identity_nofollow(parent)?;
    match state {
        State::Absent => match fs::remove_file(&dest) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(WtError::io(&dest, e)),
        },
        State::File(bytes, _executable) => {
            let mut tmp =
                tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
            tmp.write_all(bytes).map_err(|e| WtError::io(&dest, e))?;
            #[cfg(unix)]
            tmp.as_file()
                .set_permissions(fs::Permissions::from_mode(if *_executable {
                    0o755
                } else {
                    0o644
                }))
                .map_err(|e| WtError::io(&dest, e))?;
            tmp.as_file()
                .sync_all()
                .map_err(|e| WtError::io(&dest, e))?;
            if ops_trash::dir_identity_nofollow(parent)? != identity {
                return Err(bad("changed parent"));
            }
            tmp.persist(&dest)
                .map_err(|e| WtError::io(&dest, e.error))?;
        }
        State::Link(target) => {
            let tmp = tempfile::tempdir_in(parent).map_err(|e| WtError::io(parent, e))?;
            let link = tmp.path().join("link");
            symlink(target, &link).map_err(|e| WtError::io(&link, e))?;
            if ops_trash::dir_identity_nofollow(parent)? != identity {
                return Err(bad("changed parent"));
            }
            fs::rename(&link, &dest).map_err(|e| WtError::io(&dest, e))?;
        }
    }
    crate::ops_promote::journal::sync_dir(parent)
}
struct IndexLock(PathBuf, bool);
impl Drop for IndexLock {
    fn drop(&mut self) {
        if self.1 {
            let _ = fs::remove_file(&self.0);
        }
    }
}
/// Roll back exactly the selected changes, preserving a durable inverse.
/// ```
/// let _ = vibe_wt::git_client::rollback_selected_changes;
/// ```
pub fn rollback_selected_changes(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveRollbackOptions,
) -> WtResult<SelectiveRollbackReport> {
    rollback_selected_changes_with_env(
        worktree_root,
        selection,
        known_paths,
        opts,
        &WtEnv::from_process(),
    )
}
/// Use the caller’s trusted history settings for partial and whole rollback.
pub fn rollback_selected_changes_with_env(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveRollbackOptions,
    env: &WtEnv,
) -> WtResult<SelectiveRollbackReport> {
    rollback(
        worktree_root,
        selection,
        known_paths,
        opts,
        env,
        RollbackFailpoint::None,
    )
}
/// Inject a deterministic failure without changing the normal public policy.
/// ```
/// let _ = vibe_wt::git_client::rollback_selected_changes_with_failpoint;
/// ```
#[doc(hidden)]
pub fn rollback_selected_changes_with_failpoint(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveRollbackOptions,
    fp: RollbackFailpoint,
) -> WtResult<SelectiveRollbackReport> {
    rollback(
        worktree_root,
        selection,
        known_paths,
        opts,
        &WtEnv::from_process(),
        fp,
    )
}
fn rollback(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveRollbackOptions,
    env: &WtEnv,
    fp: RollbackFailpoint,
) -> WtResult<SelectiveRollbackReport> {
    let paths = selection
        .resolve_selected_paths(known_paths)
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if paths.is_empty() {
        return Err(bad("no selected leaf paths"));
    }
    if opts.dry_run {
        return without_preview_writes(|| {
            let repo = RepoContext::discover(worktree_root)?;
            crate::lease::ensure_unleased_strict_readonly(
                &repo.git_common_dir,
                worktree_root,
                "retry rollback",
            )?;
            let (_, partial_paths) = prepare(&repo, &root(&repo)?, &paths, selection)?;
            Ok(SelectiveRollbackReport {
                rollback_id: None,
                op_id: None,
                rolled_back_paths: paths,
                partial_paths,
                dry_run: true,
            })
        });
    }
    let repo = RepoContext::discover(worktree_root)?;
    let p = root(&repo)?;
    let c = &repo.git_common_dir;
    let _lease = crate::lease::acquire_mutation_lease_guard(c, &p, "retry rollback")?;
    let (targets, partial_paths) =
        without_preview_writes(|| prepare(&repo, &p, &paths, selection))?;
    let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &p)?;
    let index = admin.join("index");
    let lock_path = admin.join("index.lock");
    let op_id = next_op_id();
    let mut index_published = false;
    let mut locked = ops_trash::open_regular_nofollow(&lock_path, true, Some(true))?;
    let mut guard = IndexLock(lock_path.clone(), true);
    unmerged(&p)?;
    let branch = super::optional_git(&repo, &p, &["symbolic-ref", "-q", "HEAD"])?;
    let snapshot_paths = targets.keys().cloned().collect::<Vec<_>>();
    // No compensation (and therefore no rewrite) on a failed partial capture.
    let mut whole = Vec::new();
    for (rel, target) in &targets {
        if let Some(before) = &target.before {
            let path = leaf(&p, rel)?;
            let mut current = Vec::new();
            ops_trash::open_regular_nofollow(&path, false, None)?
                .take(before.len() as u64 + 1)
                .read_to_end(&mut current)
                .map_err(|e| WtError::io(&path, e))?;
            if current != *before {
                return Err(bad("File changed; refresh the diff and retry"));
            }
            crate::local_history::capture_before_reversible_revert(
                &p, env, rel, before, "rollback", &op_id,
            )?;
        } else {
            whole.push(PathBuf::from(rel));
        }
    }
    let snapshot =
        ops_trash::stage_rollback_snapshot(c, &p, branch.as_deref(), &snapshot_paths, 0)?;
    let id = &snapshot.rollback_id;
    let result = (|| {
        let tmp = tempfile::tempdir_in(&admin).map_err(|e| WtError::io(&admin, e))?;
        let next = tmp.path().join("index");
        match ops_trash::open_regular_nofollow(&index, false, None) {
            Ok(mut f) => {
                let mut bytes = vec![];
                f.read_to_end(&mut bytes)
                    .map_err(|e| WtError::io(&index, e))?;
                fs::write(&next, bytes).map_err(|e| WtError::io(&next, e))?;
            }
            Err(e) => {
                if fs::symlink_metadata(&index).is_ok() {
                    return Err(e);
                }
                command(&p, Some(&next), &["read-tree", "--empty"])?;
            }
        }
        for (rel, target) in &targets {
            if let Some((mode, oid)) = &target.index {
                command(
                    &p,
                    Some(&next),
                    &[
                        "update-index",
                        "--add",
                        "--cacheinfo",
                        &format!("{mode},{oid},{rel}"),
                    ],
                )?;
            } else {
                command(
                    &p,
                    Some(&next),
                    &["update-index", "--force-remove", "--", rel],
                )?;
            }
        }
        locked
            .write_all(&fs::read(&next).map_err(|e| WtError::io(&next, e))?)
            .and_then(|_| locked.sync_all())
            .map_err(|e| WtError::io(&lock_path, e))?;
        if !whole.is_empty() {
            crate::local_history::hooks::before_paths_mutation(
                c,
                &p,
                env,
                &whole,
                Some(&op_id),
                crate::local_history::HistoryReason::BeforeRollback,
                Some("rollback"),
            );
        }
        for (rel, target) in &targets {
            apply(&p, rel, &target.state)?;
            if fp == RollbackFailpoint::AfterWorktreeBeforeJournal {
                return Err(bad("injected after first worktree application"));
            }
        }
        record_git_client_journal(
            c,
            op_id.clone(),
            GitClientUndoPayload::Rollback {
                rollback_id: id.clone(),
                worktree_path: p.clone(),
                paths: snapshot_paths,
            },
            rollback_summary(&paths, selection),
        )?;
        if matches!(
            fp,
            RollbackFailpoint::AfterJournalBeforeRename | RollbackFailpoint::FailJournalRetirement
        ) {
            return Err(bad("injected before index rename"));
        }
        fs::rename(&lock_path, &index).map_err(|e| WtError::io(&index, e))?;
        index_published = true;
        guard.1 = false;
        if fp == RollbackFailpoint::AfterRenameBeforeSync {
            return Err(bad("injected sync_dir failure"));
        }
        crate::ops_promote::journal::sync_dir(&admin)
    })();
    drop(locked);
    drop(guard);
    if let Err(error) = result {
        if index_published {
            return Err(recovery(
                id,
                &op_id,
                format!("sync_dir failed after index publication: {error}"),
            ));
        }
        let mut errors = vec![];
        let retired = if fp == RollbackFailpoint::FailJournalRetirement {
            Err(bad("injected journal retirement failure"))
        } else {
            retire_compensated_entry(c, &op_id)
        };
        if let Err(e) = retired {
            errors.push(e.to_string());
        }
        if let Err(e) = ops_trash::restore_rollback_snapshot_with_held_lease(c, id, &p, false) {
            errors.push(e.to_string());
        }
        if !errors.is_empty() {
            return Err(recovery(
                id,
                &op_id,
                format!("{error}; compensation: {}", errors.join("; ")),
            ));
        }
        let _ = ops_trash::remove_tree_nofollow(&c.join("vwt/trash/rollbacks").join(id));
        return Err(error);
    }
    Ok(SelectiveRollbackReport {
        rollback_id: Some(id.clone()),
        op_id: Some(op_id),
        rolled_back_paths: paths,
        partial_paths,
        dry_run: false,
    })
}

fn rollback_summary(paths: &[String], selection: &SelectionSet) -> String {
    if paths.len() != 1 {
        return format!("rolled back {} files", paths.len());
    }
    let path = &paths[0];
    let Some(hunks) = selection
        .hunk_selections()
        .get(path)
        .filter(|hs| !hs.is_empty())
    else {
        return format!("rolled back {path}");
    };
    let mut details = Vec::new();
    let whole = hunks.iter().filter(|h| h.lines.is_none()).count();
    if whole > 0 {
        details.push(format!(
            "{whole} {}",
            if whole == 1 { "hunk" } else { "hunks" }
        ));
    }
    for h in hunks {
        for r in h.lines.iter().flatten() {
            let (s, e, n) = (r.start + 1, r.end + 1, h.hunk_index + 1);
            details.push(if s == e {
                format!("line {s} of hunk {n}")
            } else {
                format!("lines {s}–{e} of hunk {n}")
            });
        }
    }
    format!("rolled back {} in {path}", details.join(", "))
}

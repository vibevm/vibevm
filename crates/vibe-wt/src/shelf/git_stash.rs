#![deny(unsafe_code)]
//! Compatibility operations for pre-existing Git stashes; never creates a stash.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::git::audit::without_preview_writes;
use crate::lease::{acquire_mutation_lease_guard, ensure_unleased_strict_readonly};

/// A resolved entry in Git's existing stash stack.
/// ```
/// let _: Option<vibe_wt::shelf::GitStashEntry> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GitStashEntry {
    pub index: usize,
    pub selector: String,
    pub oid: String,
    pub branch: Option<String>,
    pub message: String,
}
fn resolve(root: &Path, index: usize) -> WtResult<String> {
    line(&checked(
        root,
        None,
        None,
        &[
            "rev-parse",
            "--verify",
            &format!("stash@{{{index}}}^{{commit}}"),
        ],
    )?)
}
fn drop_pinned(root: &Path, index: usize, oid: &str, backup: &str) -> WtResult<()> {
    if !matches!(resolve(root, index), Ok(current) if current == oid) {
        return Err(invalid(format!(
            "stash stack drift; refusing drop; backup retained at {backup}"
        )));
    }
    checked(
        root,
        None,
        None,
        &["stash", "drop", &format!("stash@{{{index}}}")],
    )
    .map_err(|e| invalid(format!("{e}; backup retained at {backup}")))?;
    Ok(())
}
/// List existing stashes without audit, index refresh, or metadata writes.
/// ```
/// let _ = vibe_wt::shelf::list_git_stashes;
/// ```
pub fn list_git_stashes(worktree_root: &Path) -> WtResult<Vec<GitStashEntry>> {
    without_preview_writes(|| {
        let (_, root) = selected_context(worktree_root)?;
        let bytes = checked(
            &root,
            None,
            None,
            &["stash", "list", "--format=%gd%x00%H%x00%gs"],
        )?;
        text(&bytes)?
            .lines()
            .map(|row| {
                let mut fields = row.splitn(3, '\0');
                let selector = fields
                    .next()
                    .ok_or_else(|| invalid("missing stash selector"))?;
                let oid = fields.next().ok_or_else(|| invalid("missing stash oid"))?;
                let message = fields
                    .next()
                    .ok_or_else(|| invalid("missing stash message"))?;
                let index = selector
                    .strip_prefix("stash@{")
                    .and_then(|s| s.strip_suffix('}'))
                    .ok_or_else(|| invalid("invalid stash selector"))?
                    .parse()
                    .map_err(invalid)?;
                let branch = message
                    .strip_prefix("WIP on ")
                    .or_else(|| message.strip_prefix("On "))
                    .and_then(|s| s.split_once(':'))
                    .map(|(s, _)| s.to_owned());
                Ok(GitStashEntry {
                    index,
                    selector: selector.into(),
                    oid: oid.into(),
                    branch,
                    message: message.into(),
                })
            })
            .collect()
    })
}
/// Render a bounded patch for an existing stash, including untracked payloads.
/// ```
/// let _ = vibe_wt::shelf::preview_git_stash_diff;
/// ```
pub fn preview_git_stash_diff(worktree_root: &Path, index: usize) -> WtResult<String> {
    without_preview_writes(|| {
        let (_, root) = selected_context(worktree_root)?;
        let oid = resolve(&root, index)?;
        let third = git(
            &root,
            None,
            None,
            &["rev-parse", "--verify", &format!("{oid}^3")],
        )?;
        let mut args = vec!["stash", "show", "-p"];
        if third.success {
            args.push("--include-untracked");
        }
        args.push(&oid);
        let bytes = checked(&root, None, None, &args)?;
        let mut result = String::from_utf8_lossy(&bytes).into_owned();
        if result.len() > 256 * 1024 {
            let mut end = 256 * 1024;
            while !result.is_char_boundary(end) {
                end -= 1;
            }
            result.truncate(end);
            result.push_str("\n[truncated]\n");
        }
        Ok(result)
    })
}
/// Apply a pinned stash; pop first protects its commit with a durable backup ref.
/// ```
/// let _ = vibe_wt::shelf::apply_git_stash;
/// ```
pub fn apply_git_stash(
    worktree_root: &Path,
    index: usize,
    pop: bool,
    dry_run: bool,
) -> WtResult<String> {
    if dry_run {
        return without_preview_writes(|| {
            let (repo, root) = selected_context(worktree_root)?;
            ensure_unleased_strict_readonly(&repo.git_common_dir, &root, "retry stash apply")?;
            Ok(format!(
                "would {} {}",
                if pop { "pop" } else { "apply" },
                resolve(&root, index)?
            ))
        });
    }
    let (repo, root) = selected_context(worktree_root)?;
    let _lease = acquire_mutation_lease_guard(&repo.git_common_dir, &root, "retry stash apply")?;
    let oid = resolve(&root, index)?;
    let backup = if pop {
        Some(
            crate::ops_journal::backup_refs::create_unified_backup_ref_at_common(
                &repo.git_common_dir,
                &format!("stash-{index}"),
                &oid,
            )?,
        )
    } else {
        None
    };
    crate::local_history::hooks::before_worktree_mutation(
        &repo.git_common_dir,
        &root,
        &crate::WtEnv::empty(),
        None,
        crate::local_history::HistoryReason::BeforeRestore,
        Some("stash apply"),
    );
    checked(&root, None, None, &["stash", "apply", &oid]).map_err(|e| {
        invalid(format!(
            "{e}; stash retained{}",
            backup
                .as_ref()
                .map(|b| format!("; backup {b}"))
                .unwrap_or_default()
        ))
    })?;
    if let Some(b) = &backup {
        drop_pinned(&root, index, &oid, b)?;
    }
    Ok(format!(
        "applied {oid}{}",
        backup.map(|b| format!("; backup {b}")).unwrap_or_default()
    ))
}
/// Drop only after preserving the exact commit; dry run returns its OID.
/// ```
/// let _ = vibe_wt::shelf::drop_git_stash_with_backup;
/// ```
pub fn drop_git_stash_with_backup(
    worktree_root: &Path,
    index: usize,
    dry_run: bool,
) -> WtResult<String> {
    if dry_run {
        return without_preview_writes(|| {
            let (repo, root) = selected_context(worktree_root)?;
            ensure_unleased_strict_readonly(&repo.git_common_dir, &root, "retry stash drop")?;
            resolve(&root, index)
        });
    }
    let (repo, root) = selected_context(worktree_root)?;
    let _lease = acquire_mutation_lease_guard(&repo.git_common_dir, &root, "retry stash drop")?;
    use crate::ops_journal::{
        GitClientUndoPayload, next_op_id, record_git_client_journal, writers::InFlightBackupScope,
    };
    let common = &repo.git_common_dir;
    let _scope = InFlightBackupScope::enter(common)?;
    let raw = checked(
        &root,
        None,
        None,
        &[
            "log",
            "-g",
            "-1",
            "--format=%H%x1f%gs",
            &format!("stash@{{{index}}}"),
        ],
    )?;
    let (oid, message) = text(&raw)?
        .trim_end_matches(['\n', '\r'])
        .split_once("\x1f")
        .ok_or_else(|| invalid("missing stash reflog entry"))?;
    let backup = crate::ops_journal::backup_refs::create_unified_backup_ref_at_common(
        &repo.git_common_dir,
        &format!("stash-{index}"),
        &oid,
    )?;
    drop_pinned(&root, index, &oid, &backup)?;
    let payload = GitClientUndoPayload::StashDrop {
        worktree_path: root.clone(),
        oid: oid.into(),
        message: message.into(),
        backup_ref: backup.clone(),
    };
    if let Err(e) = record_git_client_journal(common, next_op_id(), payload, "stash drop") {
        checked(&root, None, None, &["stash", "store", "-m", message, oid]).map_err(|restore| {
            invalid(format!(
                "{e}; stash restore failed: {restore}; backup {backup}"
            ))
        })?;
        return Err(e);
    }
    Ok(backup)
}

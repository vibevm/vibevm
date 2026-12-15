//! Ref-only merge for branches without a live checkout.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::family::{FamilyDocument, FamilyStore, local_branch_ref};
use target_resolve::{branch_parent, pre, remote_still_exists_notice};

#[derive(Debug, Default, Clone)]
/// ```
/// use vibe_wt::ops_merge::MergeBranchOptions;
/// ```
pub struct MergeBranchOptions {
    pub source_branch: String,
    pub target: Option<String>,
    pub expected_target_oid: Option<String>,
    pub keep_branch: bool,
    pub group_id: Option<String>,
    pub yes: bool,
    pub is_tty: bool,
}
pub(crate) fn has_shelf(repo: &RepoContext, doc: &FamilyDocument, source: &str) -> WtResult<bool> {
    let Some(id) = doc
        .branches
        .get(&local_branch_ref(source))
        .and_then(|b| b.shelf_id.as_deref())
    else {
        return Ok(false);
    };
    let m = crate::ShelfStore::new(&repo.git_common_dir).read_manifest(id)?;
    Ok(!m.staged_entries.is_empty()
        || !m.working_entries.is_empty()
        || !m.untracked_entries.is_empty())
}
pub(crate) fn resolve(
    repo: &RepoContext,
    doc: &FamilyDocument,
    source: &str,
    explicit: Option<&str>,
) -> WtResult<(String, String, String)> {
    validate_branch_name(source)?;
    let source_oid = resolve_ref_commit(repo, &local_branch_ref(source))?
        .ok_or_else(|| pre("source branch does not exist"))?;
    let target = match explicit {
        Some(t) => t.to_owned(),
        None => branch_parent(repo, doc, source)?
            .unwrap_or(repo.default_branch_with_offline(true)?.branch),
    };
    validate_branch_name(&target)?;
    let old = resolve_ref_commit(repo, &local_branch_ref(&target))?
        .ok_or_else(|| pre("target branch does not exist"))?;
    Ok((target, source_oid, old))
}
/// ```
/// use vibe_wt::ops_merge::run_merge_branch;
/// ```
pub fn run_merge_branch(
    cwd: &Path,
    env: &WtEnv,
    opts: &MergeBranchOptions,
) -> WtResult<MergeReport> {
    let repo = RepoContext::discover(cwd)?;
    validate_branch_name(&opts.source_branch)?;
    let wts = repo.list_worktrees()?;
    if let Some(w) = wts
        .iter()
        .find(|w| !w.is_prunable && w.branch.as_deref() == Some(&opts.source_branch))
    {
        return run_merge(
            &w.path,
            env,
            &MergeOptions {
                keep: opts.keep_branch,
                target: opts.target.clone(),
                expected_target_oid: opts.expected_target_oid.clone(),
                group_id: opts.group_id.clone(),
                yes: opts.yes,
                is_tty: opts.is_tty,
                ..Default::default()
            },
        );
    }
    let store = FamilyStore::new(&repo.git_common_dir);
    let doc = crate::family::overlay_live_inventory(&store)?;
    if has_shelf(&repo, &doc, &opts.source_branch)? {
        return Err(pre(
            "branch has shelved uncommitted changes; switch to it and commit or discard before merging",
        ));
    }
    let (target, source, old) = resolve(&repo, &doc, &opts.source_branch, opts.target.as_deref())?;
    if target == opts.source_branch {
        return Err(pre("source and target are the same branch"));
    }
    let target_wt = wts
        .iter()
        .find(|w| !w.is_prunable && w.branch.as_deref() == Some(&target));
    let _lease = target_wt
        .map(|w| {
            crate::lease::acquire_owner_serialized_lease_guard(
                &repo.git_common_dir,
                &w.path,
                env,
                crate::lease::OWNER_SYNC_WAIT,
                "wait for target release",
            )
        })
        .transpose()?;
    let fresh = repo.list_worktrees()?;
    if fresh
        .iter()
        .any(|w| w.branch.as_deref() == Some(&opts.source_branch))
        || fresh
            .iter()
            .find(|w| w.branch.as_deref() == Some(&target))
            .map(|w| &w.path)
            != target_wt.map(|w| &w.path)
        || resolve_ref_commit(&repo, &local_branch_ref(&target))?.as_deref() != Some(&old)
        || opts.expected_target_oid.as_ref().is_some_and(|p| p != &old)
    {
        return Err(pre("branch or target checkout changed; retry"));
    }
    let no_changes = is_ancestor(&repo, &source, &old)?;
    if !no_changes && !is_ancestor(&repo, &old, &source)? {
        return Err(pre("deferred branch is not fast-forwardable"));
    }
    let new = if no_changes { &old } else { &source };
    if let Some(w) = target_wt {
        check_target_worktree_non_overlapping(&repo, &w.path, &old, new)?;
    }
    let _scope = crate::ops_journal::writers::InFlightBackupScope::enter(&repo.git_common_dir)?;
    let backup = |branch: &str, oid: &str| {
        crate::ops_journal::backup_refs::create_unified_backup_ref_at_common(
            &repo.git_common_dir,
            branch,
            oid,
        )
    };
    let source_backup = backup(&opts.source_branch, &source)?;
    let target_backup = backup(&target, &old)?;
    repo.git_checked(
        &repo.git_common_dir,
        &["update-ref", &local_branch_ref(&target), new, &old],
    )?;
    if let Some(w) = target_wt {
        if let Err(e) = repo.git_checked(
            &w.path,
            &[
                "-c",
                "submodule.recurse=false",
                "read-tree",
                "-m",
                "-u",
                &old,
                new,
            ],
        ) {
            repo.git_checked(
                &repo.git_common_dir,
                &["update-ref", &local_branch_ref(&target), &old, new],
            )?;
            return Err(e);
        }
    }
    if !opts.keep_branch {
        repo.git_checked(
            &repo.git_common_dir,
            &[
                "update-ref",
                "-d",
                &local_branch_ref(&opts.source_branch),
                &source,
            ],
        )?;
        crate::family::record_deleted_branch(&store, &opts.source_branch)?;
    }
    crate::family::reconcile(&store)?;
    let mut report = MergeReport {
        source_branch: opts.source_branch.clone(),
        target_branch: target,
        old_target_oid: old.clone(),
        new_target_oid: new.clone(),
        no_changes,
        also_deleted_branches: vec![],
        switched_to_branch: None,
        carried_outside_git: vec![],
        remote_notice: remote_still_exists_notice(&doc, &opts.source_branch),
        group_id: opts.group_id.clone(),
        undo_id: None,
        removed_trash_id: None,
        retain_until_epoch_secs: None,
        preserved_outside_git: vec![],
        purged_immediately: false,
        rebased: false,
        squashed: false,
        backup_ref: Some(source_backup),
        target_worktree_synced: target_wt.map(|w| w.path.clone()),
        worktree_removed: false,
        preserved_reason: Some("deferred branch merged without removing a place".into()),
    };
    report.undo_id = Some(crate::ops_journal::writers::record_deferred_merge_journal(
        &repo.git_common_dir,
        &report,
        source,
        target_backup,
    )?);
    Ok(report)
}

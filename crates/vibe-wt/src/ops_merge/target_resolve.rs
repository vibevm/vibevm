//! Merge target selection and read-only previews.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::family::{FamilyDocument, FamilyStore, display_branch_name, local_branch_ref};
use serde::{Deserialize, Serialize};

/// A choice that never silently crosses physical and logical parentage.
#[derive(Debug, Clone, PartialEq, Eq)]
/// ```
/// use vibe_wt::ops_merge::target_resolve::MergeTargetChoice;
/// ```
pub enum MergeTargetChoice {
    Resolved {
        target: String,
        place_parent: Option<String>,
        branch_parent: Option<String>,
    },
    Diverged {
        place_parent: String,
        branch_parent: String,
        place_command: String,
        branch_command: String,
    },
}
/// ```
/// use vibe_wt::ops_merge::target_resolve::resolve_merge_target_choice;
/// ```
pub fn resolve_merge_target_choice(
    repo: &RepoContext,
    doc: &FamilyDocument,
    source_worktree: &Path,
    source_branch: &str,
    explicit_target: Option<&str>,
    default_branch: &str,
) -> WtResult<MergeTargetChoice> {
    if let Some(t) = explicit_target {
        validate_branch_name(t)?;
        return Ok(MergeTargetChoice::Resolved {
            target: t.into(),
            place_parent: None,
            branch_parent: None,
        });
    }
    let place_parent = crate::family::merge_target::omitted_in_doc(
        repo,
        doc,
        source_worktree,
        default_branch,
        true,
    )?;
    let branch_parent = branch_parent(repo, doc, source_branch)?;
    if let Some(b) = &branch_parent {
        if b != &place_parent && b != source_branch {
            return Ok(MergeTargetChoice::Diverged {
                place_command: format!("vwt merge --target {place_parent}"),
                branch_command: format!("vwt merge --target {b}"),
                place_parent,
                branch_parent: b.clone(),
            });
        }
    }
    Ok(MergeTargetChoice::Resolved {
        target: place_parent.clone(),
        place_parent: Some(place_parent),
        branch_parent,
    })
}
pub(crate) fn branch_parent(
    repo: &RepoContext,
    doc: &FamilyDocument,
    source: &str,
) -> WtResult<Option<String>> {
    let parent = doc
        .branches
        .get(&local_branch_ref(source))
        .and_then(|b| b.merge_target.as_deref().or(b.logical_parent.as_deref()))
        .map(display_branch_name);
    if let Some(p) = parent {
        validate_branch_name(p)?;
        if resolve_ref_commit(repo, &local_branch_ref(p))?.is_some() {
            return Ok(Some(p.into()));
        }
    }
    Ok(None)
}
pub(crate) fn chosen(c: MergeTargetChoice) -> WtResult<String> {
    match c {
        MergeTargetChoice::Resolved { target, .. } => Ok(target),
        MergeTargetChoice::Diverged {
            place_command,
            branch_command,
            ..
        } => Err(pre(format!(
            "place and branch parents differ; choose `{place_command}` or `{branch_command}`"
        ))),
    }
}
pub(crate) fn pre(reason: impl Into<String>) -> WtError {
    WtError::MergePrecondition {
        reason: reason.into(),
    }
}
/// ```
/// use vibe_wt::ops_merge::target_resolve::remote_still_exists_notice;
/// ```
pub fn remote_still_exists_notice(doc: &FamilyDocument, source_branch: &str) -> Option<String> {
    let obs = doc
        .branches
        .get(&local_branch_ref(source_branch))?
        .remote_cache
        .as_ref()?;
    let mut evidence = vec![];
    if let Some(r) = &obs.tracking_ref {
        evidence.push(format!("tracking ref {r}"));
    }
    if let Some(pr) = &obs.pull_request {
        evidence.push(format!("PR #{}, {}", pr.number, pr.state));
    }
    (!evidence.is_empty()).then(|| format!("Branch {source_branch} merged locally; cached remote observation: {} (not checked online)", evidence.join(", ")))
}
/// ```
/// use vibe_wt::ops_merge::target_resolve::validate_branch_merge_cli_flags;
/// ```
pub fn validate_branch_merge_cli_flags(
    branch: Option<&str>,
    rebase: bool,
    squash: bool,
    message: Option<&str>,
    carry: &[PathBuf],
    purge_now: bool,
) -> WtResult<()> {
    if branch.is_some() && (rebase || squash || message.is_some() || !carry.is_empty() || purge_now)
    {
        return Err(WtError::InvalidInput { field: "branch".into(), reason: "deferred/shelved branch merge moves refs only and cannot combine with --rebase, --squash, -m, --carry, or --purge-now".into() });
    }
    Ok(())
}
/// ```
/// use vibe_wt::ops_merge::target_resolve::filter_dirty_excluding_carried_untracked;
/// ```
pub fn filter_dirty_excluding_carried_untracked(
    repo: &RepoContext,
    source_root: &Path,
    carry_paths: &[PathBuf],
) -> WtResult<Vec<String>> {
    let paths = place_fate::validate_paths(source_root, None, carry_paths)?;
    let out = repo.git(
        source_root,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "-uall",
        ],
    )?;
    if !out.success {
        return Err(pre("cannot inspect source status"));
    }
    let mut records = out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty());
    let mut dirty = vec![];
    while let Some(row) = records.next() {
        if row.len() < 4 {
            return Err(pre("malformed status"));
        }
        let name = String::from_utf8_lossy(&row[3..]).into_owned();
        if &row[..2] != b"??" || !paths.contains(&name) {
            dirty.push(name);
        }
        if row[..2].iter().any(|b| matches!(b, b'R' | b'C')) {
            if let Some(old) = records.next() {
                dirty.push(String::from_utf8_lossy(old).into_owned());
            }
        }
    }
    Ok(dirty)
}
#[derive(Debug, Serialize)]
/// ```
/// use vibe_wt::ops_merge::target_resolve::MergeCarryDryRunPreview;
/// ```
pub struct MergeCarryDryRunPreview {
    pub base: crate::ops_dry_run::MergeDryRunReport,
    pub carry_paths: Vec<String>,
}
/// ```
/// use vibe_wt::ops_merge::target_resolve::preview_merge_with_carry;
/// ```
pub fn preview_merge_with_carry(
    cwd: &Path,
    env: &WtEnv,
    opts: &MergeOptions,
    purge_now: bool,
) -> WtResult<MergeCarryDryRunPreview> {
    crate::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(cwd)?;
        let source = repo
            .worktree_root
            .as_deref()
            .ok_or_else(|| pre("merge requires a worktree"))?;
        let doc = crate::family::overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
        let branch = repo.git_checked(source, &["symbolic-ref", "--short", "HEAD"])?;
        let target = chosen(resolve_merge_target_choice(
            &repo,
            &doc,
            source,
            &branch,
            opts.target.as_deref(),
            &repo.default_branch_with_offline(true)?.branch,
        )?)?;
        let wt = repo
            .list_worktrees()?
            .into_iter()
            .find(|w| w.branch.as_deref() == Some(&target));
        let dest = wt
            .as_ref()
            .map(|w| w.path.as_path())
            .ok_or_else(|| pre("carry requires a checked-out target worktree"))?;
        let carry_paths = place_fate::validate_paths(source, Some(dest), &opts.carry_paths)?;
        let base = crate::ops_dry_run::preview_merge_with_purge(cwd, env, opts, purge_now)?;
        Ok(MergeCarryDryRunPreview { base, carry_paths })
    })
}
/// ```
/// use vibe_wt::ops_merge::target_resolve::preview_merge_branch_readonly;
/// ```
pub fn preview_merge_branch_readonly(
    cwd: &Path,
    env: &WtEnv,
    source_branch: &str,
    explicit_target: Option<&str>,
) -> WtResult<serde_json::Value> {
    crate::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(cwd)?;
        let doc = crate::family::overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
        let (target, source, old) =
            deferred_branch::resolve(&repo, &doc, source_branch, explicit_target)?;
        let _ = env;
        Ok(
            serde_json::json!({"source_branch":source_branch, "target_branch":target,
            "fast_forwardable":is_ancestor(&repo, &old, &source)?,
            "has_shelf":deferred_branch::has_shelf(&repo, &doc, source_branch)?,
            "remote_notice":remote_still_exists_notice(&doc, source_branch)}),
        )
    })
}
/// Options controlling [`run_merge`].
///
/// ```
/// use vibe_wt::ops_merge::MergeOptions;
///
/// let opts = MergeOptions::default();
/// assert!(!opts.rebase);
/// assert!(!opts.squash);
/// assert!(!opts.keep);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeOptions {
    pub carry_paths: Vec<PathBuf>,
    pub group_id: Option<String>,
    /// Reject mutation if the local target no longer has this commit.
    pub expected_target_oid: Option<String>,
    /// Target branch name (defaults to repository default branch).
    pub target: Option<String>,
    /// Rebase the source branch onto target (`--no-update-refs`) before advancing.
    pub rebase: bool,
    /// Squash branch commits (and any dirty changes after recording `refs/vwt/backup/<branch>`).
    pub squash: bool,
    /// Commit message used when `--squash` creates a squashed commit.
    pub message: Option<String>,
    /// Keep the source worktree after merging (`--keep` / `--no-remove`).
    pub keep: bool,
    /// Drain staged trash synchronously when removing the merged worktree.
    pub foreground: bool,
    /// Ephemeral one-shot hook approval (`--yes`).
    pub yes: bool,
    /// Whether stdin/stderr are attached to an interactive TTY.
    pub is_tty: bool,
}

/// Structured result returned by [`run_merge`].
///
/// ```
/// use vibe_wt::ops_merge::MergeReport;
///
/// let report = MergeReport {
///     no_changes: false, also_deleted_branches: vec![], switched_to_branch: None,
///     carried_outside_git: vec![], remote_notice: None, group_id: None,
///     removed_trash_id: None, retain_until_epoch_secs: None,
///     preserved_outside_git: vec![],
///     undo_id:None,purged_immediately: false,
///     source_branch: "feat".to_owned(),
///     target_branch: "main".to_owned(),
///     old_target_oid: "aaa".to_owned(),
///     new_target_oid: "bbb".to_owned(),
///     rebased: false,
///     squashed: false,
///     backup_ref: None,
///     target_worktree_synced: None,
///     worktree_removed: true,
///     preserved_reason: None,
/// };
/// assert!(report.worktree_removed);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeReport {
    #[serde(default)]
    pub no_changes: bool,
    #[serde(default)]
    pub also_deleted_branches: Vec<String>,
    #[serde(default)]
    pub switched_to_branch: Option<String>,
    #[serde(default)]
    pub carried_outside_git: Vec<String>,
    #[serde(default)]
    pub remote_notice: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub undo_id: Option<String>,
    #[serde(default)]
    pub removed_trash_id: Option<String>,
    #[serde(default)]
    pub retain_until_epoch_secs: Option<u64>,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub purged_immediately: bool,
    /// Source branch merged into target.
    pub source_branch: String,
    /// Target branch advanced by CAS `update-ref`.
    pub target_branch: String,
    /// Commit OID of `target_branch` prior to advance.
    pub old_target_oid: String,
    /// New commit OID of `target_branch` after advance.
    pub new_target_oid: String,
    /// True if `--rebase` ran.
    pub rebased: bool,
    /// True if `--squash` ran.
    pub squashed: bool,
    /// `refs/vwt/backup/<branch>` created prior to `--squash`, if any.
    pub backup_ref: Option<String>,
    /// Path of the target worktree synced via `read-tree -m -u`, if checked out.
    pub target_worktree_synced: Option<PathBuf>,
    /// True if the merged source worktree was removed afterward.
    pub worktree_removed: bool,
    /// Reason the source worktree was preserved (one of the 6 safety conditions), if kept.
    pub preserved_reason: Option<String>,
}

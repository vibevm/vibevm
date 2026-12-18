//! Local fast-forward with cooperative checkout leases and recoverable ref updates.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
pub(crate) mod obstruction;
use crate::ops_journal::*;
use crate::{
    ops_remove::gates::{
        dirty_files_porcelain_z, git_operation_in_progress, resolve_worktree_git_dir,
    },
    *,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Default to the living parent or default branch.
/// ```
/// assert!(vibe_wt::AdvanceOptions::default().target.is_none());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct AdvanceOptions {
    pub target: Option<String>,
    pub expected_target_oid: Option<String>,
}
/// A local promotion and its recovery point, if executed.
/// ```
/// use vibe_wt::AdvanceReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct AdvanceReport {
    pub dry_run: bool,
    pub source_branch: String,
    pub target_branch: String,
    pub old_target_oid: String,
    pub new_target_oid: String,
    pub already_up_to_date: bool,
    #[serde(default)]
    pub undo_id: Option<String>,
    pub backup_ref: Option<String>,
    pub target_worktree_synced: Option<PathBuf>,
}

fn pre(reason: impl Into<String>) -> WtError {
    WtError::MergePrecondition {
        reason: reason.into(),
    }
}
fn target(
    repo: &RepoContext,
    cwd: &Path,
    source: &Path,
    branch: &str,
    default: &str,
    raw: Option<&str>,
    preview: bool,
) -> WtResult<String> {
    let Some(raw) = raw.map(str::trim) else {
        if preview {
            let doc =
                family::overlay_live_inventory(&family::FamilyStore::new(&repo.git_common_dir))?;
            return family::merge_target::omitted_in_doc(repo, &doc, source, default, true);
        }
        return family::merge_target::omitted(repo, source, default);
    };
    if raw == "@" {
        return Ok(branch.into());
    }
    if raw == "^" {
        return Ok(default.into());
    }
    if ["@{u}", "@{upstream}", "refs/remotes/"]
        .iter()
        .any(|p| raw.starts_with(p))
    {
        return Err(WtError::InvalidInput {
            field: "target".into(),
            reason:
                "`vwt advance` promotes a local branch only; use `vwt publish` to push to a remote"
                    .into(),
        });
    }
    let norm = selector::strip_trailing_seps(raw);
    if raw.starts_with("id:") || raw.starts_with("path:") || is_node_id_token(norm) {
        return resolve_worktree_selector(repo, cwd, Some(raw))?
            .branch
            .ok_or_else(|| pre("selected worktree has detached HEAD"));
    }
    let name = raw.strip_prefix("branch:").unwrap_or(norm);
    if name.is_empty() {
        return Err(WtError::InvalidInput {
            field: "target".into(),
            reason: "empty branch selector".into(),
        });
    }
    validate_branch_name(name)?;
    Ok(name.into())
}
fn checkout(trees: &[WorktreeInfo], source: &Path, target: &str) -> WtResult<Option<PathBuf>> {
    let mut hits = trees
        .iter()
        .filter(|w| !w.is_prunable && w.path != source && w.branch.as_deref() == Some(target));
    let first = hits.next().map(|w| w.path.clone());
    if hits.next().is_some() {
        return Err(pre(format!("multiple checkouts of `{target}`")));
    }
    Ok(first)
}
fn idle(repo: &RepoContext, p: &Path) -> WtResult<()> {
    if let Some(op) = git_operation_in_progress(&resolve_worktree_git_dir(repo, p)?) {
        return Err(pre(format!("git `{op}` in progress in `{}`", p.display())));
    }
    Ok(())
}
const WAIT: &str = "wait for the active agent or operation to exit";

/// Check a local advance offline without writing metadata or acquiring leases.
/// ```
/// use vibe_wt::preview_advance;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn preview_advance(cwd: &Path, env: &WtEnv, opts: &AdvanceOptions) -> WtResult<AdvanceReport> {
    git::audit::without_preview_writes(|| {
        advance(
            cwd,
            env,
            opts,
            true,
            |_, _, _, _| unreachable!(),
            append_entry_locked,
        )
    })
}
/// Fast-forward a local branch, synchronizing its checkout when open.
/// ```
/// use vibe_wt::run_advance;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_advance(cwd: &Path, env: &WtEnv, opts: &AdvanceOptions) -> WtResult<AdvanceReport> {
    run_advance_with_sync(cwd, env, opts, |repo, path, old, new| {
        repo.git(
            path,
            &[
                "-c",
                "submodule.recurse=false",
                "read-tree",
                "-m",
                "-u",
                old,
                new,
            ],
        )
    })
}
fn run_advance_with_sync<F>(
    cwd: &Path,
    env: &WtEnv,
    opts: &AdvanceOptions,
    sync_fn: F,
) -> WtResult<AdvanceReport>
where
    F: FnOnce(&RepoContext, &Path, &str, &str) -> WtResult<GitCommandOutput>,
{
    advance(cwd, env, opts, false, sync_fn, append_entry_locked)
}
fn advance<F>(
    cwd: &Path,
    env: &WtEnv,
    opts: &AdvanceOptions,
    dry_run: bool,
    sync_fn: F,
    append_fn: impl FnOnce(&Path, &JournalLockGuard, &JournalEntry) -> WtResult<String>,
) -> WtResult<AdvanceReport>
where
    F: FnOnce(&RepoContext, &Path, &str, &str) -> WtResult<GitCommandOutput>,
{
    let repo = RepoContext::discover(cwd)?;
    let source = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| pre("advance requires a checkout"))?;
    let source_branch = repo
        .git_checked(source, &["symbolic-ref", "--quiet", "HEAD"])
        .ok()
        .and_then(|s| s.strip_prefix("refs/heads/").map(str::to_owned))
        .ok_or_else(|| pre("advance requires an attached local branch"))?;
    let initial = repo.git_checked(
        source,
        &["--no-optional-locks", "rev-parse", "--verify", "HEAD"],
    )?;
    let default = repo
        .default_branch_with_offline(dry_run || env.offline)?
        .branch;
    let target_branch = target(
        &repo,
        cwd,
        source,
        &source_branch,
        &default,
        opts.target.as_deref(),
        dry_run,
    )?;
    let twt = checkout(&repo.list_worktrees()?, source, &target_branch)?;
    use crate::git::canonicalize_with_parents;
    let mut paths = vec![canonicalize_with_parents(source)];
    paths.extend(twt.as_deref().map(canonicalize_with_parents));
    paths.sort();
    paths.dedup();
    let common = &repo.git_common_dir;
    let mut guards = Vec::new();
    if dry_run {
        for p in &paths {
            lease::ensure_unleased_or_owned_readonly(common, p, env, WAIT)?;
        }
    } else {
        for p in &paths {
            lease::ensure_op_lock_file_for_live(common, p)?;
        }
        for p in &paths {
            lease::ensure_not_foreign_leased_readonly(common, p, env, WAIT)?;
        }
        for p in &paths {
            guards.push(lease::acquire_owner_serialized_lease_guard(
                common,
                p,
                env,
                lease::OWNER_SYNC_WAIT,
                WAIT,
            )?);
        }
    }
    let trees = repo.list_worktrees()?;
    if !trees
        .iter()
        .any(|w| w.path == source && w.branch.as_deref() == Some(source_branch.as_str()))
        || checkout(&trees, source, &target_branch)? != twt
    {
        return Err(pre("checkout changed while acquiring advance leases"));
    }
    idle(&repo, source)?;
    if !repo
        .git_checked(
            source,
            &["diff-files", "--name-only", "--diff-filter=U", "-z"],
        )?
        .is_empty()
    {
        return Err(pre("unmerged source index"));
    }
    let dirty = dirty_files_porcelain_z(&repo, source)?;
    if !dirty.is_empty() {
        return Err(WtError::DirtyWorktree {
            path: source.into(),
            detail: dirty.join(", "),
        });
    }
    let new = repo.git_checked(source, &["rev-parse", "--verify", "HEAD"])?;
    if new != initial {
        return Err(pre("source HEAD moved while acquiring advance leases"));
    }
    let local = format!("refs/heads/{target_branch}");
    let old =
        ops_merge::resolve_ref_commit(&repo, &local)?.ok_or_else(|| WtError::WorktreeNotFound {
            query: target_branch.clone(),
        })?;
    if let Some(exp) = &opts.expected_target_oid
        && exp != &old
    {
        return Err(pre(format!(
            "target `{target_branch}` moved from expected `{exp}` to `{old}`"
        )));
    }
    if !env.offline {
        let (reference, oid) = resolve_effective_target(&repo, &target_branch)?;
        if reference != local && oid != old {
            return Err(pre(format!(
                "local target `{target_branch}` is behind upstream `{reference}`"
            )));
        }
    }
    let same = source_branch == target_branch || new == old;
    let mut report = AdvanceReport {
        dry_run,
        source_branch: source_branch.clone(),
        target_branch: target_branch.clone(),
        old_target_oid: old.clone(),
        new_target_oid: new.clone(),
        already_up_to_date: same,
        undo_id: None,
        backup_ref: None,
        target_worktree_synced: None,
    };
    if same {
        return Ok(report);
    }
    if !ops_merge::is_ancestor(&repo, &old, &new)? {
        return Err(pre(format!(
            "branch `{source_branch}` is not fast-forwardable onto `{target_branch}`; run `vwt rebase {target_branch}` first"
        )));
    }
    if let Some(path) = &twt {
        idle(&repo, path)?;
        ops_merge::check_target_worktree_non_overlapping(&repo, path, &old, &new)?;
        obstruction::check_target_worktree_obstructions(&repo, path, &old, &new)?;
    }
    if dry_run {
        return Ok(report);
    }
    let jlock = acquire_journal_lock(common)?;
    let _backup_gc_guard =
        crate::ops_journal::writers::InFlightBackupScope::enter(&repo.git_common_dir)?;
    let backup = backup_refs::create_unified_backup_ref_at_common(common, &target_branch, &old)?;
    let dir = common.to_string_lossy();
    let update = |name: &str, to: &str, from: &str| {
        repo.git_checked(
            common,
            &[
                "--git-dir",
                &dir,
                "update-ref",
                "--no-deref",
                name,
                to,
                from,
            ],
        )
    };

    // Capture before CAS: afterwards HEAD no longer matches even a clean index.
    if let Some(path) = &twt {
        crate::local_history::hooks::before_worktree_mutation(
            common,
            path,
            env,
            None,
            crate::local_history::HistoryReason::BeforeAdvance,
            Some("advance"),
        );
    }
    update(&local, &new, &old)?;
    report.backup_ref = Some(backup.clone());
    if let Some(path) = twt {
        let detail = match sync_fn(&repo, &path, &old, &new) {
            Ok(out) if out.success => {
                report.target_worktree_synced = Some(path);
                None
            }
            Ok(out) => Some(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
            Err(e) => Some(e.to_string()),
        };
        if let Some(detail) = detail {
            let rb = repo.git(
                common,
                &[
                    "--git-dir",
                    &dir,
                    "update-ref",
                    "--no-deref",
                    &local,
                    &old,
                    &new,
                ],
            );
            return Err(WtError::TargetSyncFailed {
                target: target_branch,
                old_oid: old,
                rollback_ok: rb.as_ref().is_ok_and(|o| o.success),
                detail,
            });
        }
    }
    let mut entry = JournalEntry::new(
        JournalVerb::Advance,
        true,
        format!("advanced `{target_branch}`"),
    );
    entry.worktree_path = Some(canonicalize_with_parents(source));
    entry.branch = Some(source_branch);
    entry.before_oid = Some(new.clone());
    entry.after_oid = Some(new.clone());
    entry.target_branch = Some(target_branch.clone());
    entry.target_before_oid = Some(old.clone());
    entry.target_after_oid = Some(new.clone());
    entry.target_worktree_path = report.target_worktree_synced.clone();
    entry.backup_refs.push(backup.clone());
    report.undo_id = Some(append_fn(common, &jlock, &entry).map_err(|e| {
        post_mutation_journal_err(
            "advance",
            &format!("target branch `{target_branch}`"),
            &old,
            &new,
            &backup,
            e,
        )
    })?);
    Ok(report)
}
#[cfg(test)]
#[test]
fn advance_injected_sync_failure_rolls_back_cas_on_nonzero_and_io_error() {
    failure_case(false)
}
#[cfg(test)]
#[test]
fn advance_injected_append_failure_reports_recovery() {
    failure_case(true)
}
#[cfg(test)]
fn failure_case(append: bool) {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Tester"]);
    git(&["config", "user.email", "tester@example.invalid"]);
    fs::write(root.join("notes.txt"), "base").unwrap();
    git(&["add", "notes.txt"]);
    git(&["commit", "-qm", "base"]);
    let old = git(&["rev-parse", "main"]);
    git(&["worktree", "add", "-qb", "topic", "topic"]);
    fs::write(root.join("topic/feature"), "new").unwrap();
    git(&["-C", "topic", "add", "feature"]);
    git(&["-C", "topic", "commit", "-qm", "feature"]);
    fs::write(root.join("notes.txt"), "dirty").unwrap();
    if append {
        git(&["branch", "release"]);
        let new = git(&["rev-parse", "topic"]);
        let mut backup = String::new();
        let err = advance(
            &root.join("topic"),
            &WtEnv::empty(),
            &AdvanceOptions {
                target: Some("release".into()),
                ..Default::default()
            },
            false,
            |_, _, _, _| unreachable!(),
            |_, _, e| {
                backup = e.backup_refs[0].clone();
                Err(pre("injected"))
            },
        )
        .unwrap_err();
        assert!(matches!(err, WtError::InvalidInput { .. }));
        for text in [&old, &new, &backup, "do not blindly retry"] {
            assert!(err.to_string().contains(text))
        }
        assert_eq!(git(&["rev-parse", "release"]), new);
        assert_eq!(git(&["rev-parse", &backup]), old);
        return;
    }
    for io in [false, true] {
        let result = run_advance_with_sync(
            &root.join("topic"),
            &WtEnv::empty(),
            &AdvanceOptions {
                target: Some("main".into()),
                ..Default::default()
            },
            |_, _, before, after| {
                assert_eq!(git(&["rev-parse", "refs/heads/main"]), after);
                assert_eq!(before, old);
                assert!(
                    git(&[
                        "for-each-ref",
                        "--format=%(objectname)",
                        "refs/vwt/backup/main/"
                    ])
                    .lines()
                    .any(|oid| oid == before)
                );
                if io {
                    return Err(WtError::io(
                        root,
                        std::io::Error::other("injected sync io failure"),
                    ));
                }
                Ok(GitCommandOutput {
                    status_code: Some(128),
                    stdout: vec![],
                    stderr: b"injected read-tree failure".to_vec(),
                    success: false,
                })
            },
        );
        assert!(
            matches!(
                result,
                Err(WtError::TargetSyncFailed {
                    rollback_ok: true,
                    ..
                })
            ),
            "{result:?}"
        );
        assert_eq!(git(&["rev-parse", "main"]), old);
        assert!(list_entries(&root.join(".git")).unwrap().is_empty());
        assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"dirty");
    }
}

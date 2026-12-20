#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{git::audit::without_preview_writes, ops_journal::*};
use std::fs;

/// Commit policy; hooks run by default.
/// ```
/// assert!(vibe_wt::git_client::SelectiveCommitOptions::new("message").run_hooks);
/// ```
#[derive(Debug, Clone)]
pub struct SelectiveCommitOptions {
    pub message: String,
    pub amend: bool,
    pub run_hooks: bool,
    pub allow_pushed_amend: bool,
    pub allow_child_amend: bool,
    pub dry_run: bool,
}
impl SelectiveCommitOptions {
    /// Create a normal, hook-checked commit policy.
    /// ```
    /// assert!(!vibe_wt::git_client::SelectiveCommitOptions::new("message").amend);
    /// ```
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            amend: false,
            run_hooks: true,
            allow_pushed_amend: false,
            allow_child_amend: false,
            dry_run: false,
        }
    }
}
/// Published identifiers and captured hook output; dry runs publish nothing.
/// ```
/// let _: Option<vibe_wt::git_client::SelectiveCommitExtReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectiveCommitExtReport {
    pub branch: Option<String>,
    pub preserved_paths: Vec<String>,
    pub commit_oid: Option<String>,
    pub previous_head_oid: Option<String>,
    pub backup_ref: Option<String>,
    pub op_id: Option<String>,
    pub committed_paths: Vec<String>,
    pub affected_children: Vec<String>,
    pub amended: bool,
    pub dry_run: bool,
    pub hook_output: String,
    pub index_merge: Option<IndexMergeReport>,
}
/// Local evidence that controls amend permission; no remote fetch is performed.
/// ```
/// let _: Option<vibe_wt::git_client::AmendPreview> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmendPreview {
    pub head_oid: String,
    pub message: String,
    pub changed_paths: Vec<String>,
    pub pushed_to_refs: Vec<String>,
    pub affected_children: Vec<String>,
}
/// Transaction boundaries for integration witnesses.
/// ```
/// let _ = vibe_wt::git_client::CommitExtFailpoint::AfterJournalBeforeIndexRename;
/// ```
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitExtFailpoint {
    None,
    AfterHeadBeforeFamily,
    AfterFamilyBeforeJournal,
    AfterJournalBeforeIndexRename,
    AfterJournalAndFailCompensation,
}
pub(super) fn commit_error(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "commit".into(),
        reason: reason.to_string(),
    }
}
pub(super) fn command(p: &Path, index: Option<&Path>, args: &[&str]) -> WtResult<Vec<u8>> {
    let mut env = index
        .map(|i| vec![("GIT_INDEX_FILE", i.as_os_str())])
        .unwrap_or_default();
    let preview = odb();
    if let Some((dir, alt)) = &preview {
        env.extend([
            ("GIT_OBJECT_DIRECTORY", dir.as_os_str()),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", alt.as_os_str()),
        ]);
    }
    let mut full = vec!["--no-optional-locks", "--literal-pathspecs"];
    full.extend_from_slice(args);
    let out = crate::run_git(p, &full, &env, None)?;
    if out.success {
        Ok(out.stdout)
    } else {
        Err(commit_error(String::from_utf8_lossy(&out.stderr)))
    }
}
pub(super) fn text(b: Vec<u8>) -> WtResult<String> {
    Ok(String::from_utf8(b).map_err(commit_error)?.trim().into())
}
pub(super) use commit_support::input;
/// Commit selected raw changes with an isolated hook-visible index.
/// ```
/// let _ = vibe_wt::git_client::commit_selected_changes_ext;
/// ```
pub fn commit_selected_changes_ext(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveCommitOptions,
) -> WtResult<SelectiveCommitExtReport> {
    commit_selected_changes_ext_with_failpoint(
        worktree_root,
        selection,
        known_paths,
        opts,
        CommitExtFailpoint::None,
    )
}
/// Execute with a deterministic late transaction failure.
/// ```
/// let _ = vibe_wt::git_client::commit_selected_changes_ext_with_failpoint;
/// ```
#[doc(hidden)]
pub fn commit_selected_changes_ext_with_failpoint(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveCommitOptions,
    fp: CommitExtFailpoint,
) -> WtResult<SelectiveCommitExtReport> {
    execute(worktree_root, selection, known_paths, opts, false, fp, None)
}
#[derive(Clone, Debug)]
pub struct CommitOptions {
    pub selective: SelectiveCommitOptions,
    pub commit_exact_index: bool,
}
impl CommitOptions {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            selective: SelectiveCommitOptions::new(message),
            commit_exact_index: true,
        }
    }
}
pub type CommitReport = SelectiveCommitExtReport;
pub fn commit(
    root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &CommitOptions,
) -> WtResult<CommitReport> {
    execute(
        root,
        selection,
        known_paths,
        &opts.selective,
        opts.commit_exact_index,
        CommitExtFailpoint::None,
        None,
    )
}
pub(super) fn execute(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &SelectiveCommitOptions,
    exact: bool,
    fp: CommitExtFailpoint,
    expected: Option<&accept_op::Snapshot>,
) -> WtResult<CommitReport> {
    if opts.message.trim().is_empty() {
        return Err(commit_error("empty commit message"));
    }
    let paths = selection.resolve_selected_paths(known_paths);
    if exact && !paths.is_empty() {
        return Err(commit_error("exact index cannot include selectors"));
    }
    if paths.is_empty() && !opts.amend && !exact {
        return Err(commit_error("no selected leaf paths"));
    }
    let repo = without_preview_writes(|| RepoContext::discover(worktree_root))?;
    let p = root(&repo)?;
    let common = &repo.git_common_dir;
    let _lease = if opts.dry_run {
        None
    } else {
        Some(crate::lease::acquire_mutation_lease_guard(
            common,
            &p,
            "wait for worktree release",
        )?)
    };
    let _gate = (!opts.dry_run)
        .then(|| crate::ops_promote::journal::lease(common))
        .transpose()?;
    let mut _lists = (!opts.dry_run)
        .then(|| changelist_io::acquire(&common.join("vwt")))
        .transpose()?;
    let mut guard = staging_op::IndexGuard::acquire(&p, opts.dry_run)?;
    let temp = tempfile::tempdir().map_err(|e| WtError::io(&p, e))?;
    let _preview = opts
        .dry_run
        .then(|| PreviewObjects::enter(common, temp.path()))
        .transpose()?;
    let branch =
        without_preview_writes(|| optional_git(&repo, &p, &["symbolic-ref", "-q", "HEAD"]))?;
    let inspect = || {
        if opts.dry_run {
            crate::lease::ensure_unleased_strict_readonly(common, &p, "wait for worktree release")?;
        }
        let old = optional_git(&repo, &p, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &p)?;
        if let Some(op) = crate::ops_remove::gates::git_operation_in_progress(&admin) {
            return Err(commit_error(format!("finish {op} before committing")));
        }
        let children = preflight(&repo, &p, opts)?;
        if paths.is_empty() {
            return Ok((old, children, vec![]));
        }
        let tree = ChangeTree::inspect(&repo, &p)?;
        let mut prepared = vec![];
        for path in &paths {
            let e = tree
                .entries
                .iter()
                .find(|e| e.rel_path == *path)
                .ok_or_else(|| {
                    commit_error(format!("selected path is not a changed leaf: {path}"))
                })?
                .clone();
            let bytes = selection
                .hunk_selections()
                .get(*path)
                .filter(|h| !h.is_empty())
                .map(|h| patch_synth::partial(&repo, &p, old.as_deref(), &e, h))
                .transpose()?;
            if e.is_dir && !e.is_submodule {
                return Err(commit_error("directory prefixes cannot be committed"));
            }
            prepared.push((e, bytes));
        }
        if let Some(snapshot) = expected {
            snapshot.validate(&p)?;
        }
        Ok((old, children, prepared))
    };
    let (old, children, prepared) = without_preview_writes(inspect)?;
    let mut report = SelectiveCommitExtReport {
        branch: branch
            .as_deref()
            .map(crate::family::display_branch_name)
            .map(str::to_owned),
        preserved_paths: vec![],
        commit_oid: None,
        previous_head_oid: old.clone(),
        backup_ref: None,
        op_id: None,
        committed_paths: paths.iter().map(|s| (*s).into()).collect(),
        affected_children: children.clone(),
        amended: opts.amend,
        dry_run: opts.dry_run,
        hook_output: String::new(),
        index_merge: None,
    };
    let ci = temp.path().join("commit.index");
    let next = temp.path().join("next");
    guard.copy(&p, &next)?;
    let old_tree = staging_op::tree(&p, &next)?;
    let mut renames = vec![];
    if exact {
        guard.copy(&p, &ci)?;
    } else {
        command(
            &p,
            Some(&ci),
            &["read-tree", old.as_deref().unwrap_or("--empty")],
        )?;

        for (e, bytes) in prepared {
            if let Some(old_path) = e.old_path {
                command(
                    &p,
                    Some(&ci),
                    &["update-index", "--force-remove", "--", &old_path],
                )?;
                renames.push((old_path.clone(), e.rel_path.clone()));
                report.committed_paths.push(old_path);
            }
            if let Some(bytes) = bytes {
                let output = input(&p, &ci, &["hash-object", "-w", "--stdin"], &bytes)?;
                if !output.status.success() {
                    return Err(commit_error(String::from_utf8_lossy(&output.stderr)));
                }
                let oid = text(output.stdout)?;
                let mode = e.old_mode.or(e.new_mode).unwrap_or(0o100644);
                command(
                    &p,
                    Some(&ci),
                    &[
                        "update-index",
                        "--add",
                        "--cacheinfo",
                        &format!("{mode:o},{oid},{}", e.rel_path),
                    ],
                )?;
            } else if e.is_submodule && e.kind != ChangeKind::Deleted {
                let oid = text(command(
                    &safe_path(&p, &e.rel_path)?,
                    None,
                    &["rev-parse", "HEAD^{commit}"],
                )?)?;
                command(
                    &p,
                    Some(&ci),
                    &[
                        "update-index",
                        "--add",
                        "--cacheinfo",
                        &format!("160000,{oid},{}", e.rel_path),
                    ],
                )?;
            } else if e.kind == ChangeKind::Deleted {
                command(
                    &p,
                    Some(&ci),
                    &["update-index", "--force-remove", "--", &e.rel_path],
                )?;
            } else {
                command(&p, Some(&ci), &["add", "-A", "--", &e.rel_path])?;
            }
        }
    }
    let candidate = staging_op::tree(&p, &ci)?;
    let base = if let Some(h) = &old {
        text(command(&p, None, &["rev-parse", &format!("{h}^{{tree}}")])?)?
    } else {
        let empty = temp.path().join("empty");
        command(&p, Some(&empty), &["read-tree", "--empty"])?;
        staging_op::tree(&p, &empty)?
    };
    if base == candidate && !opts.amend {
        return Err(commit_error("empty commit delta"));
    }
    if exact {
        report.committed_paths = String::from_utf8(command(
            &p,
            None,
            &[
                "diff",
                "--name-only",
                "--no-renames",
                "-z",
                &base,
                &candidate,
            ],
        )?)
        .map_err(commit_error)?
        .split_terminator(char::from(0))
        .map(str::to_owned)
        .collect();
    }
    // A staged pure rename is the base at its new name, not a second addition.
    for (from, to) in renames {
        if let Some(h) = &old {
            let base_idx = temp.path().join("rename-base");
            command(&p, Some(&base_idx), &["read-tree", h])?;
            if staging_op::read_entry(&p, &next, &from)?.is_none()
                && staging_op::read_entry(&p, &next, &to)?
                    == staging_op::read_entry(&p, &base_idx, &from)?
            {
                staging_op::write_entry(&p, &next, &to, None)?;
            }
        }
    }
    let merge = index_merge::merge(&repo, old.as_deref(), &candidate, &next)?;
    if !merge.conflicts.is_empty() {
        return Err(WtError::IndexMergeConflict {
            report: Box::new(merge),
        });
    }
    report.preserved_paths = merge.preserved.clone();
    report.index_merge = Some(merge);
    guard.verify()?;
    if opts.dry_run {
        return Ok(report);
    }
    if let Some(lock) = _lists.as_mut() {
        lock.1 = Some(reanchor::CommitLayout::capture(&repo, &p, old.clone())?);
    }
    let new = create_candidate(
        &p,
        &ci,
        opts,
        old.as_deref(),
        &candidate,
        &mut report.hook_output,
    )?;
    let prior_index = guard.prior.clone();
    let bytes = if staging_op::tree(&p, &next)? == old_tree && prior_index.is_some() {
        prior_index.clone().unwrap_or_default()
    } else {
        fs::read(&next).map_err(|e| WtError::io(&next, e))?
    };
    guard.prepare(&bytes)?;
    if prior_index.as_ref() == Some(&bytes)
        && let Some(time) = guard.modified()?
    {
        guard.set_modified(time)?;
    }
    let prepared_index = Some(bytes);
    let _reservation = writers::InFlightBackupScope::enter(common)?;
    if opts.amend {
        report.backup_ref = Some(backup_refs::create_unified_backup_ref_at_common(
            common,
            branch.as_deref().unwrap_or("HEAD"),
            old.as_deref()
                .ok_or_else(|| commit_error("amend needs HEAD"))?,
        )?);
    }
    let op_id = next_op_id();
    let prior_family = CommitFamilySnapshot::capture(common, &p, &children)?;
    guard.verify()?;
    if branch != optional_git(&repo, &p, &["symbolic-ref", "-q", "HEAD"])? {
        return Err(commit_error("HEAD attachment drift"));
    }
    let snapshot = undo_index::save(
        &repo,
        &p,
        &op_id,
        &next,
        &old_tree,
        &guard,
        &new,
        old.as_deref(),
        branch.as_deref(),
    )?;
    let reference = branch.as_deref().unwrap_or("HEAD");
    let zero = "0".repeat(new.len());
    if let Err(e) = command(
        &p,
        None,
        &[
            "update-ref",
            "-m",
            &format!(
                "commit: {}",
                opts.message.lines().next().unwrap_or_default()
            ),
            reference,
            &new,
            old.as_deref().unwrap_or(&zero),
        ],
    ) {
        snapshot.retire(&p);
        return Err(e);
    }
    let publish = (|| {
        if fp == CommitExtFailpoint::AfterHeadBeforeFamily {
            return Err(commit_error("injected after HEAD"));
        }
        prior_family.publish(common, &new, branch.as_deref())?;
        if fp == CommitExtFailpoint::AfterFamilyBeforeJournal {
            return Err(commit_error("injected after family"));
        }
        record_git_client_journal(
            common,
            op_id.clone(),
            GitClientUndoPayload::Commit {
                before_oid: old.clone(),
                after_oid: new.clone(),
                branch: branch.clone(),
                worktree_path: p.clone(),
                backup_ref: report.backup_ref.clone(),
                amended: opts.amend,
            },
            {
                let short_oid = &new[..new.len().min(7)];
                let verb = if opts.amend { "amended" } else { "committed" };
                let branch_short = branch.as_deref().map(crate::family::display_branch_name);
                match branch_short {
                    Some(b) => format!("{verb} {short_oid} on {b}"),
                    None => format!("{verb} {short_oid}"),
                }
            },
        )?;
        if matches!(
            fp,
            CommitExtFailpoint::AfterJournalBeforeIndexRename
                | CommitExtFailpoint::AfterJournalAndFailCompensation
        ) {
            return Err(commit_error("injected final rename failure"));
        }
        snapshot.publish(
            &repo,
            &p,
            &next,
            _lists
                .as_ref()
                .ok_or_else(|| commit_error("missing changelist lock"))?,
            &mut guard,
        )?;
        Ok(())
    })();
    if let Err(error) = publish {
        snapshot.retire(&p);
        return Err(compensate_commit(
            &repo,
            &p,
            &op_id,
            opts.amend,
            branch.as_deref(),
            old.as_deref(),
            &new,
            &report.backup_ref,
            &prior_index,
            &prepared_index,
            &prior_family,
            fp,
            error,
        ));
    }
    if opts.run_hooks {
        let mut capture = |args: &[&str], data: &[u8]| {
            if let Ok(out) = input(&p, &ci, args, data) {
                for bytes in [out.stdout, out.stderr] {
                    if !bytes.is_empty() {
                        if !report.hook_output.is_empty() && !report.hook_output.ends_with('\n') {
                            report.hook_output.push('\n');
                        }
                        report
                            .hook_output
                            .push_str(&String::from_utf8_lossy(&bytes));
                    }
                }
            }
        };
        capture(&["hook", "run", "--ignore-missing", "post-commit"], &[]);
        if opts.amend {
            capture(
                &[
                    "hook",
                    "run",
                    "--ignore-missing",
                    "post-rewrite",
                    "--",
                    "amend",
                ],
                format!("{} {new}\n", old.as_deref().unwrap_or_default()).as_bytes(),
            );
        }
        report.hook_output = report
            .hook_output
            .split('\n')
            .map(crate::display::safe_text)
            .collect::<Vec<_>>()
            .join("\n");
    }
    report.commit_oid = Some(new);
    report.op_id = Some(op_id);
    Ok(report)
}

fn preflight(repo: &RepoContext, p: &Path, opts: &SelectiveCommitOptions) -> WtResult<Vec<String>> {
    if !opts.amend {
        return Ok(vec![]);
    }
    let preview = inspect_last_commit_for_amend(repo, p)?;
    if !preview.pushed_to_refs.is_empty() && !opts.allow_pushed_amend {
        return Err(commit_error("amend requires allow_pushed_amend"));
    }
    if !preview.affected_children.is_empty() && !opts.allow_child_amend {
        return Err(commit_error("amend requires allow_child_amend"));
    }
    let branch = optional_git(repo, p, &["symbolic-ref", "-q", "--short", "HEAD"])?;
    if branch.is_some()
        && repo
            .list_worktrees()?
            .iter()
            .any(|w| w.branch == branch && crate::git::canonicalize_with_parents(&w.path) != p)
    {
        return Err(commit_error("branch is checked out in another worktree"));
    }
    Ok(preview.affected_children)
}

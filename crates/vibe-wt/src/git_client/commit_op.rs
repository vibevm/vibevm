#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{git::audit::without_preview_writes, ops_journal::*};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectiveCommitExtReport {
    pub commit_oid: Option<String>,
    pub previous_head_oid: Option<String>,
    pub backup_ref: Option<String>,
    pub op_id: Option<String>,
    pub committed_paths: Vec<String>,
    pub affected_children: Vec<String>,
    pub amended: bool,
    pub dry_run: bool,
    pub hook_output: String,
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
    let env = index
        .map(|i| vec![("GIT_INDEX_FILE", i.as_os_str())])
        .unwrap_or_default();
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
// The writer runs alongside wait_with_output's concurrent stdout/stderr drains.
pub(super) fn input(
    p: &Path,
    index: &Path,
    args: &[&str],
    bytes: &[u8],
) -> WtResult<std::process::Output> {
    let mut cmd = Command::new("git");
    for var in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    cmd.current_dir(p)
        .env("GIT_INDEX_FILE", index)
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("--literal-pathspecs");
    for (key, fallback) in [("user.name", "vwt"), ("user.email", "vwt@localhost")] {
        let out = crate::run_git(p, &["config", "--get", key], &[], None)?;
        if out.status_code == Some(1) {
            cmd.args(["-c", &format!("{key}={fallback}")]);
        } else if !out.success {
            return Err(commit_error(String::from_utf8_lossy(&out.stderr)));
        }
    }
    let mut child = cmd
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| WtError::io(p, e))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| commit_error("missing stdin"))?;
    std::thread::scope(|s| {
        let writer = s.spawn(move || stdin.write_all(bytes));
        let output = child.wait_with_output().map_err(|e| WtError::io(p, e))?;
        let written = writer
            .join()
            .map_err(|_| commit_error("stdin writer panicked"))?;
        if output.status.success() {
            written.map_err(|e| WtError::io(p, e))?;
        }
        Ok(output)
    })
}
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
    if opts.message.trim().is_empty() {
        return Err(commit_error("empty commit message"));
    }
    let paths = selection.resolve_selected_paths(known_paths);
    if paths.is_empty() && !opts.amend {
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
    let inspect = || {
        if opts.dry_run {
            crate::lease::ensure_unleased_strict_readonly(common, &p, "wait for worktree release")?;
        }
        let old = optional_git(&repo, &p, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let children = preflight(&repo, &p, opts)?;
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
        Ok((old, children, prepared))
    };
    let (old, children, prepared) = without_preview_writes(inspect)?;
    let mut report = SelectiveCommitExtReport {
        commit_oid: None,
        previous_head_oid: old.clone(),
        backup_ref: None,
        op_id: None,
        committed_paths: paths.iter().map(|s| (*s).into()).collect(),
        affected_children: children.clone(),
        amended: opts.amend,
        dry_run: opts.dry_run,
        hook_output: String::new(),
    };
    if opts.dry_run {
        return Ok(report);
    }
    let branch = optional_git(&repo, &p, &["symbolic-ref", "-q", "HEAD"])?;
    let index = p.join(text(command(
        &p,
        None,
        &["rev-parse", "--git-path", "index"],
    )?)?);
    let lock_path = index.with_file_name("index.lock");
    let mut lock_file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|e| WtError::io(&lock_path, e))?;
    let mut lock = CommitIndexLock {
        path: lock_path.clone(),
        owned: true,
    };
    let prior_index = match fs::read(&index) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(WtError::io(&index, e)),
    };
    let temp = tempfile::tempdir().map_err(|e| WtError::io(&p, e))?;
    let ci = temp.path().join("commit.index");
    command(
        &p,
        Some(&ci),
        &["read-tree", old.as_deref().unwrap_or("--empty")],
    )?;
    let mut entries = paths.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
    for (e, bytes) in prepared {
        if let Some(old_path) = e.old_path {
            command(
                &p,
                Some(&ci),
                &["update-index", "--force-remove", "--", &old_path],
            )?;
            entries.push(old_path);
        }
        if let Some(bytes) = bytes {
            let output = input(&p, &ci, &["hash-object", "-w", "--stdin"], &bytes)?;
            if !output.status.success() {
                return Err(commit_error(String::from_utf8_lossy(&output.stderr)));
            }
            let oid = text(output.stdout)?;
            let mode = e.new_mode.or(e.old_mode).unwrap_or(0o100644);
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
    let mut args = vec!["commit", "-F", "-"];
    if opts.amend {
        args.extend(["--amend", "--allow-empty"]);
    }
    if !opts.run_hooks {
        args.push("--no-verify");
    }
    let output = input(&p, &ci, &args, opts.message.as_bytes());
    let outcome = match output {
        Ok(out) => {
            report.hook_output = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if out.status.success() {
                Ok(())
            } else {
                Err(commit_error(format!(
                    "commit hook failed:\n{}",
                    report.hook_output
                )))
            }
        }
        Err(e) => Err(e),
    };
    let observed = optional_git(&repo, &p, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    if observed == old {
        if let Some(b) = &report.backup_ref {
            command(&p, None, &["update-ref", "-d", b])?;
        }
        return Err(outcome
            .err()
            .unwrap_or_else(|| commit_error("commit did not advance HEAD")));
    }
    let new = observed.ok_or_else(|| commit_error("HEAD disappeared during commit"))?;
    let next = temp.path().join("next_real.index");
    let mut prepared_index = None;
    let publish = (|| {
        outcome?;
        if fp == CommitExtFailpoint::AfterHeadBeforeFamily {
            return Err(commit_error("injected after HEAD"));
        }
        if let Some(bytes) = &prior_index {
            fs::write(&next, bytes).map_err(|e| WtError::io(&next, e))?;
        } else {
            command(&p, Some(&next), &["read-tree", "--empty"])?;
        }
        let mut reset = vec!["reset", "--mixed", &new, "--"];
        reset.extend(entries.iter().map(String::as_str));
        if !entries.is_empty() {
            command(&p, Some(&next), &reset)?;
        }
        let bytes = fs::read(&next).map_err(|e| WtError::io(&next, e))?;
        prepared_index = Some(bytes.clone());
        lock_file
            .write_all(&bytes)
            .and_then(|_| lock_file.sync_all())
            .map_err(|e| WtError::io(&lock_path, e))?;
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
        fs::rename(&lock_path, &index).map_err(|e| WtError::io(&index, e))?;
        lock.owned = false;
        Ok(())
    })();
    if let Err(error) = publish {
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

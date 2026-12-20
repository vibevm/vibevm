#![deny(unsafe_code)]
//! Explicit selections for commit and reversible rollback.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{
    RepoContext, WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git::audit::without_preview_writes,
    git_client::*,
};
use clap::Args;
use std::{
    fs,
    path::{Path, PathBuf},
};
/// Commit explicitly selected changes, or amend HEAD.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::cli::CommitArgs>();
/// ```
#[derive(Debug, Clone, Args)]
pub struct CommitArgs {
    #[arg(short = 'm', long, conflicts_with = "file")]
    pub message: Option<String>,
    #[arg(short = 'F', long)]
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub amend: bool,
    #[arg(long)]
    pub allow_pushed: bool,
    #[arg(long)]
    pub allow_child_impact: bool,
    #[arg(long)]
    pub paths: Vec<String>,
    #[arg(long)]
    pub changelist: Option<String>,
    #[arg(long)]
    pub hunks: Vec<String>,
    #[arg(long)]
    pub all: bool,
    #[arg(long)]
    pub no_verify: bool,
    #[arg(long)]
    pub dry_run: bool,
}
/// Roll back explicitly selected changes with a durable undo snapshot.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::cli::RollbackArgs>();
/// ```
#[derive(Debug, Clone, Args)]
pub struct RollbackArgs {
    #[arg(long)]
    pub paths: Vec<String>,
    #[arg(long)]
    pub changelist: Option<String>,
    #[arg(long)]
    pub hunks: Vec<String>,
    #[arg(long)]
    pub all: bool,
    #[arg(long)]
    pub dry_run: bool,
}
fn bad(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "selection".into(),
        reason: reason.to_string(),
    }
}
fn validate(path: &str, known: &[String]) -> WtResult<()> {
    if path.is_empty()
        || path.contains([':', '\\', '\0'])
        || Path::new(path).is_absolute()
        || path
            .split('/')
            .any(|p| p.is_empty() || matches!(p, "." | "..") || p.eq_ignore_ascii_case(".git"))
        || !known.iter().any(|p| p == path)
    {
        return Err(bad(format!("expected a safe changed leaf path: {path}")));
    }
    Ok(())
}
pub(super) fn parse(spec: &str) -> WtResult<(&str, HunkSelection)> {
    let (left, tail) = spec
        .rsplit_once(':')
        .ok_or_else(|| bad("expected path:hunk[:start-end]"))?;
    let (path, number, lines) = if let Some((start, end)) = tail.split_once('-') {
        let (path, number) = left
            .rsplit_once(':')
            .ok_or_else(|| bad("missing hunk index"))?;
        let start = super::staging::positive(start)? - 1;
        let end = super::staging::positive(end)? - 1;
        if start > end {
            return Err(bad("line range start exceeds end"));
        }
        (path, number, Some(vec![LineRange { start, end }]))
    } else {
        (left, tail, None)
    };
    if path.contains(':') {
        return Err(bad("colon in path"));
    }
    Ok((
        path,
        HunkSelection {
            hunk_index: super::staging::positive(number)? - 1,
            lines,
        },
    ))
}
pub(super) fn select(
    cwd: &Path,
    all: bool,
    paths: &[String],
    list: Option<&str>,
    hunks: &[String],
    allow_empty: bool,
) -> WtResult<(RepoContext, PathBuf, SelectionSet, Vec<String>)> {
    select_inner(cwd, all, paths, list, hunks, allow_empty, false)
}
fn select_inner(
    cwd: &Path,
    all: bool,
    paths: &[String],
    list: Option<&str>,
    hunks: &[String],
    allow_empty: bool,
    active: bool,
) -> WtResult<(RepoContext, PathBuf, SelectionSet, Vec<String>)> {
    without_preview_writes(|| {
        if !active && !all && paths.is_empty() && list.is_none() && hunks.is_empty() && !allow_empty
        {
            return Err(bad(
                "an explicit --all, --paths, --hunks or --changelist selector is required",
            ));
        }
        let repo = RepoContext::discover(cwd)?;
        let root = repo
            .worktree_root
            .clone()
            .ok_or_else(|| bad("working tree required"))?;
        let tree = ChangeTree::inspect(&repo, &root)?;
        let known: Vec<_> = tree.entries.iter().map(|e| e.rel_path.clone()).collect();
        let mut whole_paths = if all { known.clone() } else { vec![] };
        let mut selection = SelectionSet::default();
        if list.is_some() || active {
            let live = live::Live::inspect(&repo, &root, &tree)?;
            whole_paths.extend(live.selected(list, &mut selection)?);
        }
        whole_paths.extend_from_slice(paths);
        for path in &whole_paths {
            validate(path, &known)?;
        }
        let partial = std::mem::take(&mut selection);
        selection.select_all(&whole_paths);
        for (path, picks) in partial.hunk_selections() {
            for h in picks {
                selection.select_hunk(path, h.clone());
            }
        }
        for spec in hunks.iter().flat_map(|s| s.split(',')) {
            let (path, hunk) = parse(spec)?;
            validate(path, &known)?;
            selection.select_hunk(path, hunk);
        }
        Ok((repo, root, selection, known))
    })
}
pub(super) fn plural_files(n: usize) -> String {
    if n == 1 {
        "1 file".into()
    } else {
        format!("{n} files")
    }
}
fn selection_details(
    repo: &RepoContext,
    root: &Path,
    selection: &SelectionSet,
) -> WtResult<std::collections::BTreeMap<String, String>> {
    without_preview_writes(|| {
        let tree = ChangeTree::inspect(repo, root)?;
        let head = repo.git(
            root,
            &["--no-optional-locks", "rev-parse", "--verify", "HEAD"],
        )?;
        let mut out = std::collections::BTreeMap::new();
        for (path, selections) in selection
            .hunk_selections()
            .iter()
            .filter(|(_, s)| !s.is_empty())
        {
            let old = tree
                .entries
                .iter()
                .find(|e| e.rel_path == *path)
                .and_then(|e| e.old_path.as_deref());
            let (_, _, hunks) =
                inspect_raw_hunks(repo, root, head.success.then_some("HEAD"), old, path)?;
            out.insert(
                path.clone(),
                crate::shelf::hunk_summary(selections, hunks.len()),
            );
        }
        Ok(out)
    })
}
pub(super) fn print_paths(paths: &[String], details: &std::collections::BTreeMap<String, String>) {
    for path in paths {
        let suffix = details
            .get(path)
            .map(|d| format!(" ({d})"))
            .unwrap_or_default();
        println!("  {}{suffix}", safe_text(path));
    }
}
fn print_hook_lines(output: &str) {
    for line in output.lines() {
        let trimmed = line.trim();
        let header = line.starts_with('[')
            && line.split_once("] ").is_some_and(|(h, _)| {
                h.split_whitespace()
                    .last()
                    .is_some_and(|oid| oid.len() >= 7 && oid.bytes().all(|b| b.is_ascii_hexdigit()))
            });
        let stat = trimmed
            .split_whitespace()
            .next()
            .is_some_and(|n| n.parse::<usize>().is_ok())
            && (trimmed.contains(" file changed") || trimmed.contains(" files changed"));
        let detail = [
            " create mode ",
            " delete mode ",
            " rename ",
            " copy ",
            " mode change ",
            " rewrite ",
            " Date: ",
            " Author: ",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix));
        if !header && !stat && !detail {
            println!("{}", safe_text(line));
        }
    }
}
pub(crate) fn commit(
    cwd: &Path,
    env: &crate::WtEnv,
    c: CommitArgs,
    policy: DisplayPolicy,
) -> WtResult<()> {
    let implicit = !c.all && c.paths.is_empty() && c.hunks.is_empty() && c.changelist.is_none();
    let exact = if implicit {
        let repo = RepoContext::discover(cwd)?;
        let file = env
            .vibe_settings
            .clone()
            .or_else(|| env.home.as_ref().map(|p| p.join(".vibe")))
            .map(|p| p.join("settings.toml"))
            .unwrap_or_default();
        crate::config::resolve_git_settings(&repo.git_common_dir, &file)?.commit_mode
            == crate::config::CommitMode::Staging
    } else {
        false
    };
    let (repo, root, selection, known) = select_inner(
        cwd,
        c.all,
        &c.paths,
        c.changelist.as_deref(),
        &c.hunks,
        c.amend || exact,
        implicit && !exact,
    )?;
    let preview = if c.amend {
        Some(without_preview_writes(|| {
            inspect_last_commit_for_amend(&repo, &root)
        })?)
    } else {
        None
    };
    let message = match (c.message, c.file) {
        (Some(message), _) => message,
        (_, Some(file)) => {
            let file = cwd.join(file);
            fs::read_to_string(&file).map_err(|e| WtError::io(&file, e))?
        }
        _ => preview
            .as_ref()
            .map(|p| p.message.clone())
            .ok_or_else(|| bad("provide -m or -F"))?,
    };
    let subject = safe_text(message.lines().next().unwrap_or(""));
    let (details, branch) = without_preview_writes(|| {
        let details = selection_details(&repo, &root, &selection)?;
        let out = repo.git(
            &root,
            &[
                "--no-optional-locks",
                "symbolic-ref",
                "-q",
                "--short",
                "HEAD",
            ],
        )?;
        Ok::<_, WtError>((details, out.success.then(|| out.stdout_trimmed())))
    })?;
    let r = crate::git_client::commit(
        &root,
        &selection,
        &known,
        &CommitOptions {
            commit_exact_index: exact,
            selective: SelectiveCommitOptions {
                message,
                amend: c.amend,
                run_hooks: !c.no_verify,
                allow_pushed_amend: c.allow_pushed,
                allow_child_amend: c.allow_child_impact,
                dry_run: c.dry_run,
            },
        },
    )?;
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        println!(
            "{}",
            serde_json::json!({"index_merge":r.index_merge,"commit_oid":r.commit_oid,"previous_head_oid":r.previous_head_oid,
            "backup_ref":r.backup_ref,"op_id":r.op_id,"committed_paths":r.committed_paths,
            "affected_children":r.affected_children,"amended":r.amended,"dry_run":r.dry_run,"hook_output":r.hook_output})
        );
    } else if r.dry_run {
        if r.amended && r.committed_paths.is_empty() {
            println!("Would amend HEAD (message only)");
        } else {
            println!(
                "{} {}",
                if r.amended {
                    "Would amend HEAD with"
                } else {
                    "Would commit"
                },
                plural_files(r.committed_paths.len())
            );
        }
        print_paths(&r.committed_paths, &details);
        println!("index_merge: {}", serde_json::json!(r.index_merge));
        if let Some(p) = preview {
            for reference in p.pushed_to_refs {
                println!("  Pushed to: {}", safe_text(&reference));
            }
            for child in p.affected_children {
                println!("  Affected child: {}", safe_text(&child));
            }
        }
    } else {
        let oid = r.commit_oid.as_deref().unwrap_or("");
        let branch = branch
            .map(|b| format!(" on {}", safe_text(&b)))
            .unwrap_or_default();
        let mut scope = if r.amended && r.committed_paths.is_empty() {
            String::from("message only")
        } else {
            plural_files(r.committed_paths.len())
        };
        if r.committed_paths.len() == 1 {
            if let Some(detail) = details.get(&r.committed_paths[0]) {
                scope.push_str(&format!(", {detail}"));
            }
        }
        println!(
            "{} {}{branch}: {subject} ({scope})",
            if r.amended { "Amended" } else { "Committed" },
            &oid[..oid.len().min(7)],
        );
        print_paths(&r.committed_paths, &details);
        print_hook_lines(&r.hook_output);
        println!("Undo: vwt undo");
    }
    Ok(())
}
pub(crate) fn rollback(cwd: &Path, c: RollbackArgs, policy: DisplayPolicy) -> WtResult<()> {
    let (repo, root, selection, known) = select(
        cwd,
        c.all,
        &c.paths,
        c.changelist.as_deref(),
        &c.hunks,
        false,
    )?;
    let details = selection_details(&repo, &root, &selection)?;
    let r = rollback_selected_changes(
        &root,
        &selection,
        &known,
        &SelectiveRollbackOptions { dry_run: c.dry_run },
    )?;
    if !r.dry_run {
        live::reconcile_after_write(&repo, &root)?;
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        println!("{}", serde_json::to_string(&r).map_err(bad)?);
    } else {
        println!(
            "{} {}",
            if r.dry_run {
                "Would roll back"
            } else {
                "Rolled back"
            },
            plural_files(r.rolled_back_paths.len()),
        );
        print_paths(&r.rolled_back_paths, &details);
        if !r.dry_run {
            println!("Undo: vwt undo");
        }
    }
    Ok(())
}

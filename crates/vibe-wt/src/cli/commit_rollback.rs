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
    collections::BTreeSet,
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
fn parse(spec: &str) -> WtResult<(&str, HunkSelection)> {
    let (left, tail) = spec
        .rsplit_once(':')
        .ok_or_else(|| bad("expected path:hunk[:start-end]"))?;
    let (path, number, lines) = if let Some((start, end)) = tail.split_once('-') {
        let (path, number) = left
            .rsplit_once(':')
            .ok_or_else(|| bad("missing hunk index"))?;
        let start = start.parse::<usize>().map_err(bad)?;
        let end = end.parse::<usize>().map_err(bad)?;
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
            hunk_index: number.parse().map_err(bad)?,
            lines,
        },
    ))
}
fn select(
    cwd: &Path,
    all: bool,
    paths: &[String],
    list: Option<&str>,
    hunks: &[String],
    allow_empty: bool,
) -> WtResult<(RepoContext, PathBuf, SelectionSet, Vec<String>)> {
    without_preview_writes(|| {
        if !all && paths.is_empty() && list.is_none() && hunks.is_empty() && !allow_empty {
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
        if let Some(name) = list {
            let family = crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
            let place_id = match family.places.values().find(|p| Path::new(&p.path) == root) {
                Some(place) => place.id.clone(),
                None => {
                    let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &root)?;
                    if admin == repo.git_common_dir {
                        "wt0".into()
                    } else {
                        admin
                            .file_name()
                            .and_then(|n| n.to_str())
                            .ok_or_else(|| bad("missing linked checkout identity"))?
                            .to_owned()
                    }
                }
            };
            let mut view = ChangelistStore::new(&repo.git_common_dir).read_place(&place_id)?;
            let live: BTreeSet<_> = tree
                .entries
                .iter()
                .filter(|e| {
                    matches!(
                        e.kind,
                        ChangeKind::Staged
                            | ChangeKind::Modified
                            | ChangeKind::Added
                            | ChangeKind::Deleted
                            | ChangeKind::Renamed
                    )
                })
                .map(|e| e.rel_path.clone())
                .collect();
            let mut assigned = BTreeSet::new();
            for l in &mut view.lists {
                l.paths
                    .retain(|p| live.contains(p) && assigned.insert(p.clone()));
            }
            if let Some(active) = view.lists.iter_mut().find(|l| l.id == view.active_id) {
                active.paths.extend(live.difference(&assigned).cloned());
            }
            let found = view
                .lists
                .iter()
                .find(|l| l.id == name)
                .or_else(|| view.lists.iter().find(|l| l.name == name))
                .ok_or_else(|| bad(format!("unknown changelist: {name}")))?;
            whole_paths.extend(found.paths.clone());
        }
        whole_paths.extend_from_slice(paths);
        for path in &whole_paths {
            validate(path, &known)?;
        }
        let mut selection = SelectionSet::default();
        if !whole_paths.is_empty() {
            selection.select_all(&whole_paths);
        }
        for spec in hunks {
            let (path, hunk) = parse(spec)?;
            validate(path, &known)?;
            selection.select_hunk(path, hunk);
        }
        Ok((repo, root, selection, known))
    })
}
pub(crate) fn commit(cwd: &Path, c: CommitArgs, policy: DisplayPolicy) -> WtResult<()> {
    let (repo, root, selection, known) = select(
        cwd,
        c.all,
        &c.paths,
        c.changelist.as_deref(),
        &c.hunks,
        c.amend,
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
    let r = commit_selected_changes_ext(
        &root,
        &selection,
        &known,
        &SelectiveCommitOptions {
            message,
            amend: c.amend,
            run_hooks: !c.no_verify,
            allow_pushed_amend: c.allow_pushed,
            allow_child_amend: c.allow_child_impact,
            dry_run: c.dry_run,
        },
    )?;
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        println!(
            "{}",
            serde_json::json!({"commit_oid":r.commit_oid,"previous_head_oid":r.previous_head_oid,
            "backup_ref":r.backup_ref,"op_id":r.op_id,"committed_paths":r.committed_paths,
            "affected_children":r.affected_children,"amended":r.amended,"dry_run":r.dry_run,"hook_output":r.hook_output})
        );
    } else if r.dry_run {
        println!(
            "{} {} file(s)",
            if r.amended {
                "Would amend HEAD with"
            } else {
                "Would commit"
            },
            r.committed_paths.len()
        );
        for path in &r.committed_paths {
            println!("  {}", safe_text(path));
        }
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
        println!(
            "{} {} ({} file(s))\nUndo: vwt undo",
            if r.amended { "Amended" } else { "Committed" },
            &oid[..oid.len().min(12)],
            r.committed_paths.len()
        );
        if !r.hook_output.is_empty() {
            print!("{}", safe_text(&r.hook_output));
        }
    }
    Ok(())
}
pub(crate) fn rollback(cwd: &Path, c: RollbackArgs, policy: DisplayPolicy) -> WtResult<()> {
    let (_, root, selection, known) = select(
        cwd,
        c.all,
        &c.paths,
        c.changelist.as_deref(),
        &c.hunks,
        false,
    )?;
    let r = rollback_selected_changes(
        &root,
        &selection,
        &known,
        &SelectiveRollbackOptions { dry_run: c.dry_run },
    )?;
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        println!("{}", serde_json::to_string(&r).map_err(bad)?);
    } else if r.dry_run {
        println!("Would roll back {} file(s)", r.rolled_back_paths.len());
        for path in &r.rolled_back_paths {
            println!(
                "  {}{}",
                safe_text(path),
                if r.partial_paths.contains(path) {
                    " (partial)"
                } else {
                    ""
                }
            );
        }
    } else {
        println!(
            "Rolled back {} file(s) (rollback {})\nUndo: vwt undo",
            r.rolled_back_paths.len(),
            r.rollback_id.as_deref().unwrap_or("")
        );
    }
    Ok(())
}

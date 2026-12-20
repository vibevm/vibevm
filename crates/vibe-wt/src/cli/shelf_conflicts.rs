#![deny(unsafe_code)]
//! Shelf and conflict commands share domain mutation guards and read-only previews.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::commit_rollback::{plural_files, print_paths, select};
use crate::{
    RepoContext, WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git_client::*,
    lease::ensure_unleased_strict_readonly,
    shelf::*,
};
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeSet, path::Path};

/// Private shelves and compatibility with existing Git stashes.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::cli::ShelfArgs>();
/// ```
#[derive(Debug, Clone, Args)]
pub struct ShelfArgs {
    #[command(subcommand)]
    pub action: ShelfSubcommand,
}
/// Shelf operations never create a Git stash entry.
/// ```
/// let _ = vibe_wt::cli::ShelfSubcommand::List { include_stash: true };
/// ```
#[derive(Debug, Clone, Subcommand)]
pub enum ShelfSubcommand {
    /// List saved shelves, optionally including Git stashes.
    List {
        #[arg(long)]
        include_stash: bool,
    },
    /// Show a secret-masked shelf diff.
    Show { shelf_id: String },
    /// Save explicitly selected changes.
    Save {
        #[arg(short = 't', long)]
        title: Option<String>,
        #[arg(long)]
        paths: Vec<String>,
        #[arg(long)]
        changelist: Option<String>,
        #[arg(long)]
        hunks: Vec<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        keep_local: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Restore saved changes, dropping restored payloads unless retained.
    Unshelve {
        shelf_id: String,
        #[arg(long)]
        paths: Vec<String>,
        #[arg(long)]
        changelist: Option<String>,
        #[arg(long, alias = "keep")]
        keep_shelf: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Delete a private shelf.
    Delete {
        shelf_id: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// List existing Git stashes.
    StashList,
    /// Show an existing Git stash patch.
    StashShow { index: usize },
    /// Apply an existing stash; pop preserves a backup before dropping it.
    StashApply {
        index: usize,
        #[arg(long)]
        pop: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Drop an existing stash after recording its backup ref.
    StashDrop {
        index: usize,
        #[arg(long)]
        dry_run: bool,
    },
}
/// Inspect and finish Git conflict operations.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::cli::ConflictsArgs>();
/// ```
#[derive(Debug, Clone, Args)]
pub struct ConflictsArgs {
    #[command(subcommand)]
    pub action: ConflictsSubcommand,
}
/// Explicit conflict resolution and operation controls.
/// ```
/// let _ = vibe_wt::cli::ConflictsSubcommand::List;
/// ```
#[derive(Debug, Clone, Subcommand)]
pub enum ConflictsSubcommand {
    /// List unmerged paths and their conflict kinds.
    List,
    /// Resolve one unmerged leaf with exactly one strategy.
    #[command(group(clap::ArgGroup::new("strategy").required(true)))]
    Resolve {
        path: String,
        #[arg(long, group = "strategy")]
        ours: bool,
        #[arg(long, group = "strategy")]
        theirs: bool,
        #[arg(long, group = "strategy")]
        both: bool,
        #[arg(long, group = "strategy")]
        delete: bool,
        #[arg(long, group = "strategy")]
        auto_nonconflicting: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Continue the active operation once conflicts are resolved.
    Continue {
        #[arg(long)]
        dry_run: bool,
    },
    /// Abort the active operation.
    Abort {
        #[arg(long)]
        dry_run: bool,
    },
}
fn bad(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "shelf/conflicts".into(),
        reason: reason.to_string(),
    }
}
fn emit(value: &impl Serialize, p: DisplayPolicy, human: impl FnOnce()) -> WtResult<()> {
    match p {
        DisplayPolicy::Json => println!("{}", serde_json::to_string(value).map_err(bad)?),
        DisplayPolicy::Quiet => (),
        _ => human(),
    }
    Ok(())
}
fn say(text: impl AsRef<str>) {
    println!("{}", safe_text(text.as_ref()));
}
fn message(value: &impl Serialize, p: DisplayPolicy, text: String) -> WtResult<()> {
    emit(value, p, || say(text))
}
fn title_suffix(title: &Option<String>) -> String {
    title.as_ref().map_or(String::new(), |t| format!(" — {t}"))
}
fn verb(dry_run: bool, preview: &str, live: &str) -> String {
    if dry_run {
        format!("Would {preview}")
    } else {
        live.into()
    }
}
fn relative_age(ms: u64) -> String {
    let age = (chrono::Utc::now().timestamp_millis().max(0) as u64).saturating_sub(ms) / 1000;
    match age {
        0..=4 => "just now".into(),
        5..=59 => format!("{age}s ago"),
        60..=3599 => format!("{} min ago", age / 60),
        3600..=86399 => format!("{}h ago", age / 3600),
        _ => format!("{}d ago", age / 86400),
    }
}
fn print_stashes(stashes: &[GitStashEntry]) {
    for s in stashes {
        say(format!("{}: {}", s.selector, s.message));
    }
}
pub(super) fn shelf(cwd: &Path, args: ShelfArgs, p: DisplayPolicy) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let root = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| bad("working tree required"))?;
    use ShelfSubcommand::*;
    match args.action {
        List { include_stash } => {
            let shelves = list_shelves_newest_first(&repo.git_common_dir)?;
            let stashes = list_git_stashes(root)?;
            emit(&json!({"shelves": shelves, "stashes": stashes}), p, || {
                let mut printer = crate::display::human(p);
                let mut rows = vec![];
                for (i, s) in shelves.iter().enumerate() {
                    let paths: BTreeSet<_> = s
                        .staged_entries
                        .iter()
                        .chain(&s.working_entries)
                        .chain(&s.untracked_entries)
                        .map(|e| &e.path)
                        .collect();
                    if printer.is_some() {
                        rows.push(vec![
                            (i + 1).to_string(),
                            s.title
                                .as_deref()
                                .filter(|v| !v.is_empty())
                                .unwrap_or(&s.branch)
                                .to_owned(),
                            paths.len().to_string(),
                            relative_age(s.created_at_ms),
                        ]);
                        continue;
                    }
                    say(format!(
                        "{}  {} · {} · {}",
                        i + 1,
                        s.title
                            .as_deref()
                            .filter(|t| !t.is_empty())
                            .unwrap_or(&s.branch),
                        plural_files(paths.len()),
                        relative_age(s.created_at_ms)
                    ));
                }
                if let Some(h) = &mut printer {
                    if rows.is_empty() && stashes.is_empty() {
                        h.paragraph("", "No shelves or Git stashes.", 0)
                    }
                    if !rows.is_empty() {
                        h.table(&[">#", "SHELF", ">FILES", "AGE"], &rows)
                    }
                    if !stashes.is_empty() {
                        h.section();
                        h.table(
                            &["GIT STASH", "MESSAGE"],
                            &stashes
                                .iter()
                                .map(|s| vec![s.selector.clone(), s.message.clone()])
                                .collect::<Vec<_>>(),
                        )
                    }
                    return;
                }
                if include_stash || !stashes.is_empty() {
                    say("Git stash:");
                    print_stashes(&stashes);
                }
            })
        }
        Show { shelf_id } => {
            let shelf_id = resolve_shelf_selector(&repo.git_common_dir, &shelf_id)?;
            let files = inspect_shelf_preview(&repo.git_common_dir, &shelf_id)?;
            emit(&files, p, || {
                for f in &files {
                    say(format!("{} ({})", f.rel_path, f.layer));
                    for line in f.diff_text.split_terminator('\n') {
                        say(line);
                    }
                }
            })
        }
        Save {
            title,
            paths,
            changelist,
            hunks,
            all,
            keep_local,
            dry_run,
        } => {
            let (_, root, selection, known) =
                select(cwd, all, &paths, changelist.as_deref(), &hunks, false)?;
            let opts = ShelveSelectedOptions {
                title,
                keep_local,
                dry_run,
            };
            let r = shelve_selected(&root, &selection, &known, &opts)?;
            if !dry_run {
                refresh_lists(&repo, &root)?;
            }
            emit(&r, p, || {
                say(format!(
                    "{} {}{}",
                    verb(dry_run, "shelve", "Shelved"),
                    plural_files(r.shelved_paths.len()),
                    title_suffix(&r.title)
                ));
                print_paths(&r.shelved_paths, &r.hunk_details);
                if let Some(id) = &r.shelf_id {
                    let suffix = list_shelves_newest_first(&repo.git_common_dir)
                        .ok()
                        .and_then(|list| list.iter().position(|s| &s.shelf_id == id))
                        .map(|i| format!(" {}", i + 1))
                        .unwrap_or_default();
                    say(format!("Restore: vwt shelf unshelve{suffix}"));
                }
            })
        }
        Unshelve {
            shelf_id,
            paths,
            changelist,
            keep_shelf,
            dry_run,
        } => {
            let shelf_id = resolve_shelf_selector(&repo.git_common_dir, &shelf_id)?;
            let store = ShelfStore::new(&repo.git_common_dir);
            let m = store.read_manifest(&shelf_id)?;
            if let Some(name) = &changelist {
                let tree = ChangeTree::inspect(&repo, root)?;
                let live = live::Live::inspect(&repo, root, &tree)?;
                resolve_list_checked(&live.view, name)?;
            }
            let all = manifest_paths(&m);
            let selected: BTreeSet<_> = if paths.is_empty() {
                all.clone()
            } else {
                paths.iter().cloned().collect()
            };
            let dir = store.shelves_dir().join(&shelf_id);
            match unshelve_selected_with_options(
                root,
                &shelf_id,
                &ShelfRestoreOptions {
                    selected: UnshelveSelectedOptions {
                        paths: (!paths.is_empty()).then_some(paths),
                        keep_shelf,
                        dry_run,
                    },
                    target_changelist: changelist,
                },
            )? {
                ShelfRestoreOutcome::Applied { restored_paths } => {
                    if !dry_run {
                        refresh_lists(&repo, root)?;
                    }
                    let fate = if dry_run {
                        if keep_shelf || selected != all {
                            "Shelf would be kept"
                        } else {
                            "Shelf would be removed"
                        }
                    } else if !dir.try_exists().map_err(bad)? {
                        "Shelf removed"
                    } else {
                        store.read_manifest(&shelf_id)?;
                        if keep_shelf {
                            "Shelf kept (--keep)"
                        } else {
                            "Shelf kept (remaining paths)"
                        }
                    };
                    emit(
                        &json!({"applied":true,"restored_paths":restored_paths,"dry_run":dry_run}),
                        p,
                        || {
                            let action = verb(dry_run, "unshelve", "Unshelved");
                            let count = plural_files(restored_paths);
                            say(format!("{action} {count}{}", title_suffix(&m.title)));
                            for path in selected {
                                say(format!("  {path}"));
                            }
                            say(fate);
                        },
                    )
                }
                ShelfRestoreOutcome::Conflicted { conflicts } => {
                    emit(
                        &json!({"applied": false, "conflicts": conflicts, "dry_run": dry_run}),
                        p,
                        || {
                            for c in &conflicts {
                                say(format!("{}: {:?}: {}", c.path, c.kind, c.detail));
                            }
                        },
                    )?;
                    Err(bad("unshelve conflicts; shelf retained"))
                }
            }
        }
        Delete { shelf_id, dry_run } => {
            let shelf_id = resolve_shelf_selector(&repo.git_common_dir, &shelf_id)?;
            delete_shelf_safe(root, &shelf_id, dry_run)?;
            message(
                &json!({"shelf_id": shelf_id, "dry_run": dry_run}),
                p,
                format!("{} shelf", verb(dry_run, "delete", "Deleted")),
            )
        }
        StashList => {
            let stashes = list_git_stashes(root)?;
            emit(&stashes, p, || print_stashes(&stashes))
        }
        StashShow { index } => {
            let diff = preview_git_stash_diff(root, index)?;
            emit(&diff, p, || say(&diff))
        }
        StashApply {
            index,
            pop,
            dry_run,
        } => {
            let result = apply_git_stash(root, index, pop, dry_run)?;
            emit(
                &json!({"index": index, "pop": pop, "dry_run": dry_run, "result": result}),
                p,
                || say(&result),
            )
        }
        StashDrop { index, dry_run } => {
            let result = drop_git_stash_with_backup(root, index, dry_run)?;
            message(
                &json!({"index": index, "dry_run": dry_run, "result": result}),
                p,
                format!(
                    "{} stash@{{{index}}}: {result}",
                    verb(dry_run, "drop", "Dropped")
                ),
            )
        }
    }
}
mod resolution;
pub(super) use resolution::conflicts;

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
                for (i, s) in shelves.iter().enumerate() {
                    let paths: BTreeSet<_> = s
                        .staged_entries
                        .iter()
                        .chain(&s.working_entries)
                        .chain(&s.untracked_entries)
                        .map(|e| &e.path)
                        .collect();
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
                    say(&f.diff_text);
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
            keep_shelf,
            dry_run,
        } => {
            let shelf_id = resolve_shelf_selector(&repo.git_common_dir, &shelf_id)?;
            let store = ShelfStore::new(&repo.git_common_dir);
            let m = store.read_manifest(&shelf_id)?;
            let all = manifest_paths(&m);
            let selected: BTreeSet<_> = if paths.is_empty() {
                all.clone()
            } else {
                paths.iter().cloned().collect()
            };
            let dir = store.shelves_dir().join(&shelf_id);
            match unshelve_selected(
                root,
                &shelf_id,
                &UnshelveSelectedOptions {
                    paths: (!paths.is_empty()).then_some(paths),
                    keep_shelf,
                    dry_run,
                },
            )? {
                ShelfRestoreOutcome::Applied { restored_paths } => {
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
fn text_resolution(mut file: ThreeWayFile, both: bool) -> WtResult<ConflictResolution> {
    if !matches!(
        file.kind,
        ConflictFileKind::BothModified | ConflictFileKind::BothAdded
    ) {
        return Err(bad(
            "binary, special and modify/delete conflicts require a whole-side choice",
        ));
    }
    apply_non_conflicting(&mut file);
    if both {
        let ids: Vec<_> = file
            .chunks
            .iter()
            .filter(|c| !c.resolved && c.kind == ChunkKind::Conflict)
            .map(|c| c.id)
            .collect();
        for id in ids {
            apply_chunk_choice(&mut file, id, ChunkChoice::BothOursFirst)?;
        }
    }
    let remaining = file.chunks.iter().filter(|c| !c.resolved).count();
    if remaining > 0 {
        return Err(bad(format!(
            "{remaining} unresolved conflict chunks remain"
        )));
    }
    Ok(ConflictResolution::ResolvedBytes(render_resolved_bytes(
        &file,
    )?))
}
fn human_conflict_kind(kind: &ConflictFileKind) -> &'static str {
    match kind {
        ConflictFileKind::BothModified => "both modified",
        ConflictFileKind::BothAdded => "both added",
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Ours,
        } => "modified vs deleted (ours kept)",
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Theirs,
        } => "modified vs deleted (theirs kept)",
        ConflictFileKind::Binary => "binary",
        ConflictFileKind::Special => "special",
    }
}
pub(super) fn conflicts(cwd: &Path, args: ConflictsArgs, p: DisplayPolicy) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let root = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| bad("working tree required"))?;
    use ConflictsSubcommand::*;
    match args.action {
        List => {
            let set = ConflictSet::inspect(&repo, root)?;
            let mut entries = vec![];
            let mut human_rows = vec![];
            for entry in &set.entries {
                let file = inspect_three_way_conflict(&repo, root, &entry.rel_path)?;
                let chunks = file.chunks.iter().filter(|c| c.kind != ChunkKind::Common);
                let total = chunks.clone().count();
                let unresolved = chunks.filter(|c| !c.resolved).count();
                let detail = if matches!(
                    file.kind,
                    ConflictFileKind::BothModified | ConflictFileKind::BothAdded
                ) {
                    format!(
                        "{total} {}, {unresolved} unresolved",
                        if total == 1 { "chunk" } else { "chunks" }
                    )
                } else {
                    "whole-file choice".into()
                };
                human_rows.push(format!(
                    "{}: {} — {detail}",
                    entry.rel_path,
                    human_conflict_kind(&file.kind)
                ));
                entries.push(json!({"rel_path": entry.rel_path, "kind": file.kind,
                    "has_markers": entry.has_markers, "marker_lines": entry.marker_lines,
                    "total_chunks":total,"unresolved_chunks": unresolved}));
            }
            let operation = set.in_progress.map(|op| format!("{op:?}"));
            emit(
                &json!({"in_progress": operation, "other_in_progress_op": set.other_in_progress_op, "entries": entries}),
                p,
                || {
                    let name = operation.as_deref().or(set.other_in_progress_op.as_deref());
                    let mut header = name.map_or_else(
                        || "No operation in progress".into(),
                        |n| format!("{n} in progress"),
                    );
                    if let (Some(branch), Some(incoming)) =
                        (&set.current_branch, &set.incoming_label)
                    {
                        if branch != incoming {
                            header.push_str(&if set.in_progress == Some(ConflictOpKind::Rebase) {
                                format!(": {branch} onto {incoming}")
                            } else {
                                format!(": {incoming} into {branch}")
                            });
                        }
                    }
                    say(header);
                    for row in human_rows {
                        say(row)
                    }
                },
            )
        }
        Resolve {
            path,
            ours,
            theirs,
            both,
            delete,
            auto_nonconflicting: _,
            dry_run,
        } => {
            if dry_run {
                ensure_unleased_strict_readonly(
                    &repo.git_common_dir,
                    root,
                    "retry conflict resolution",
                )?;
            }
            let file = inspect_three_way_conflict(&repo, root, &path)?;
            let (strategy, description, resolution) = if ours {
                ("ours", "keeping ours", ConflictResolution::AcceptOurs)
            } else if theirs {
                ("theirs", "keeping theirs", ConflictResolution::AcceptTheirs)
            } else if delete {
                ("delete", "deleting file", ConflictResolution::DeleteFile)
            } else {
                (
                    if both { "both" } else { "auto-nonconflicting" },
                    if both {
                        "keeping both sides, ours first"
                    } else {
                        "applying non-conflicting changes"
                    },
                    text_resolution(file, both)?,
                )
            };
            if !dry_run {
                save_resolved_conflict(root, &path, resolution)?;
            }
            message(
                &json!({"path": path, "strategy": strategy, "dry_run": dry_run}),
                p,
                format!(
                    "{} {path} ({description})",
                    verb(dry_run, "resolve", "Resolved")
                ),
            )
        }
        action @ (Continue { .. } | Abort { .. }) => {
            let (continuing, dry_run) = match action {
                Continue { dry_run } => (true, dry_run),
                Abort { dry_run } => (false, dry_run),
                _ => unreachable!(),
            };
            let op = if dry_run {
                ensure_unleased_strict_readonly(
                    &repo.git_common_dir,
                    root,
                    "retry conflict operation",
                )?;
                let set = ConflictSet::inspect(&repo, root)?;
                let op = set
                    .in_progress
                    .ok_or_else(|| bad("unsupported or absent operation"))?;
                if continuing && !set.entries.is_empty() {
                    return Err(bad("unmerged entries or conflict markers remain"));
                }
                op
            } else if continuing {
                let result = continue_in_progress_op_outcome(root)?;
                let op = result.operation;
                let n = result.remaining_conflicts;
                let text = if result.completed {
                    let branch = result
                        .branch
                        .as_ref()
                        .map(|b| format!(" on {b}"))
                        .unwrap_or_default();
                    format!(
                        "{op:?} completed: {}{branch}",
                        result.head_oid.as_deref().unwrap_or("HEAD")
                    )
                } else {
                    format!(
                        "{op:?} continues: {n} {} left",
                        if n == 1 { "conflict" } else { "conflicts" }
                    )
                };
                return message(
                    &json!({"operation":op,"continuing":true,"dry_run":false,"completed":result.completed,"head_oid":result.head_oid,"branch":result.branch,"remaining_conflicts":n}),
                    p,
                    text,
                );
            } else {
                abort_in_progress_op(root)?
            };
            message(
                &json!({"operation": format!("{op:?}"), "continuing": continuing, "dry_run": dry_run}),
                p,
                format!(
                    "{} {op:?}",
                    if continuing {
                        verb(dry_run, "continue", "Continued")
                    } else {
                        verb(dry_run, "abort", "Aborted")
                    }
                ),
            )
        }
    }
}

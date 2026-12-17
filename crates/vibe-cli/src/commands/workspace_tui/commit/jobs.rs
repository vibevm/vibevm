//! Background repository inspections and mutations for Commit.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{Arc, AtomicBool, Reply, Snapshot};
use std::{collections::BTreeSet, path::Path};
use vibe_wt::{RepoContext, WtResult, family::FamilyStore, git_client::*, shelf::ShelfStore};

pub(crate) enum Mutation {
    Create(String),
    Rename(String, String),
    Delete(String),
    Active(String),
    Move(String, String),
    Continue,
    Abort,
    AddIgnore { path: String, local_exclude: bool },
}
pub(crate) enum Command {
    InspectPush,
    RunPush(PushRemoteOptions, Arc<AtomicBool>),
    RunFetch(Arc<AtomicBool>),
    RunPull(PullMode, Arc<AtomicBool>),
    LoadSnapshot,
    LoadThreeWay {
        rel_path: String,
    },
    LoadShelfPreview {
        shelf_id: String,
    },
    LoadStashPreview {
        index: usize,
    },
    SaveConflict {
        rel_path: String,
        resolution: ConflictResolution,
    },
    RunShelveSelected {
        selection: SelectionSet,
        known_paths: Vec<String>,
        title: Option<String>,
        keep_local: bool,
    },
    RunUnshelve {
        shelf_id: String,
        keep_shelf: bool,
    },
    RunRenameShelf {
        shelf_id: String,
        title: String,
    },
    RunDeleteShelf {
        shelf_id: String,
    },
    RunStashApply {
        index: usize,
        pop: bool,
    },
    RunStashDrop {
        index: usize,
    },
    #[cfg_attr(not(test), allow(dead_code))] // Legacy inspection API used by existing clients.
    LoadDiff {
        rel_path: String,
        reveal_secrets: bool,
    },
    LoadDiffAndHunks {
        rel_path: String,
        old_path: Option<String>,
        reveal_secrets: bool,
    },
    LoadAmendPreview {
        req_id: u64,
    },
    RunCommitExt {
        selection: SelectionSet,
        known_paths: Vec<String>,
        opts: SelectiveCommitOptions,
        expected_amend: Option<AmendPreview>,
    },
    PreviewUndo {
        req_id: u64,
    },
    RunUndo {
        op_id: String,
    },
    RunRollback {
        selection: SelectionSet,
        known_paths: Vec<String>,
    },
    Mutate {
        place: String,
        operation: Mutation,
    },
}
pub(super) fn conflict_paths(repo: &RepoSnapshot) -> BTreeSet<&str> {
    repo.conflicts
        .entries
        .iter()
        .map(|e| e.rel_path.as_str())
        .collect()
}
pub(crate) fn load(root: &Path) -> WtResult<Snapshot> {
    vibe_wt::git::audit::without_preview_writes(|| {
        let context = RepoContext::discover(root)?;
        let repo = inspect_repo_snapshot(root)?;
        let family = FamilyStore::new(&context.git_common_dir).read()?;
        let place = family
            .places
            .values()
            .find(|p| Path::new(&p.path) == repo.worktree_root);
        let place_id = place.map_or_else(
            || {
                if context.git_common_dir.parent() == Some(repo.worktree_root.as_path()) {
                    "wt0".into()
                } else {
                    repo.worktree_root.to_string_lossy().into_owned()
                }
            },
            |p| p.id.clone(),
        );
        let place_label = place
            .filter(|p| {
                !(p.id == "wt0" && matches!(p.label.as_str(), "main" | "master"))
                    && !family
                        .branches
                        .contains_key(&format!("refs/heads/{}", p.label))
            })
            .map_or_else(|| place_id.clone(), |p| p.label.clone());
        let mut lists = ChangelistStore::new(&context.git_common_dir).read_place(&place_id)?;
        let conflicts = conflict_paths(&repo);
        let live: BTreeSet<_> = repo
            .changes
            .entries
            .iter()
            .filter(|e| {
                !e.is_dir
                    && !conflicts.contains(e.rel_path.as_str())
                    && !matches!(
                        e.kind,
                        ChangeKind::Untracked | ChangeKind::IgnoredOwn | ChangeKind::IgnoredCache
                    )
            })
            .map(|e| e.rel_path.clone())
            .collect();
        let mut seen = BTreeSet::new();
        for list in &mut lists.lists {
            list.paths
                .retain(|p| live.contains(p) && seen.insert(p.clone()));
        }
        if let Some(active) = lists.lists.iter_mut().find(|l| l.id == lists.active_id) {
            active.paths.extend(live.difference(&seen).cloned());
        }
        lists
            .lists
            .sort_by_key(|l| (l.id != DEFAULT_CHANGELIST_ID, l.name.clone()));
        let branch = repo
            .branch
            .as_ref()
            .and_then(|b| family.branches.get(&format!("refs/heads/{b}")));
        let merge_target = branch.and_then(|b| b.merge_target.clone());
        let mut target_counts = None;
        if let Some(target) = &merge_target {
            let range = format!("HEAD...{target}");
            let out = context.git(
                &repo.worktree_root,
                &[
                    "--no-optional-locks",
                    "rev-list",
                    "--left-right",
                    "--count",
                    &range,
                    "--",
                ],
            )?;
            if out.success {
                let counts: Vec<usize> = out
                    .stdout_trimmed()
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if counts.len() == 2 {
                    target_counts = Some((counts[0], counts[1]));
                }
            }
        }
        let remote =
            inspect_remote_ahead_behind(&context, &repo.worktree_root, repo.branch.as_deref())?;
        let store = ShelfStore::new(&context.git_common_dir);
        let mut shelves = vec![];
        for p in [context.git_common_dir.join("vwt"), store.shelves_dir()] {
            match std::fs::symlink_metadata(&p) {
                Ok(m) if m.is_symlink() || !m.is_dir() => {
                    return Err(vibe_wt::WtError::MergePrecondition {
                        reason: "unsafe shelves directory".into(),
                    });
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(vibe_wt::WtError::MergePrecondition {
                        reason: format!("{}: {e}", p.display()),
                    });
                }
                _ => {}
            }
        }
        match std::fs::read_dir(store.shelves_dir()) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry.map_err(|e| vibe_wt::WtError::MergePrecondition {
                        reason: format!("{}: {e}", store.shelves_dir().display()),
                    })?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if entry
                        .file_type()
                        .map_err(|e| vibe_wt::WtError::MergePrecondition {
                            reason: e.to_string(),
                        })?
                        .is_symlink()
                    {
                        return Err(vibe_wt::WtError::MergePrecondition {
                            reason: "unsafe shelf symlink".into(),
                        });
                    }
                    if name.starts_with(".staging-") {
                        continue;
                    }
                    shelves.push(store.read_manifest(&name)?);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(vibe_wt::WtError::MergePrecondition {
                    reason: format!("{}: {e}", store.shelves_dir().display()),
                });
            }
        }
        shelves.sort_by(|a, b| a.branch.cmp(&b.branch));
        let recent_messages = context
            .git(
                &repo.worktree_root,
                &["--no-optional-locks", "log", "-n", "20", "--format=%B%x1e"],
            )
            .ok()
            .filter(|out| out.success)
            .map(|out| {
                out.stdout_trimmed()
                    .split('\u{1e}')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let stashes = vibe_wt::shelf::list_git_stashes(&repo.worktree_root).unwrap_or_default();
        let interactive_rebase =
            match vibe_wt::replay_core::read_interactive_rebase_state(&repo.worktree_root)? {
                Some(s) => super::super::log::rebase_modal::owned(&repo.worktree_root, s)?,
                None => None,
            };
        let rebase_step_subject = interactive_rebase.as_ref().and_then(|state| {
            use vibe_wt::replay_core::RebasePhase::*;
            let index = match state.phase {
                HaltedConflict => state.next_index,
                HaltedEdit => state.next_index.checked_sub(1)?,
                _ => return None,
            };
            let step = state.steps.get(index)?;
            context
                .git_checked(
                    &repo.worktree_root,
                    &["log", "-1", "--format=%s", &step.oid],
                )
                .ok()
                .map(|out| out.trim().to_owned())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    step.new_message
                        .as_deref()?
                        .lines()
                        .map(str::trim)
                        .find(|s| !s.is_empty())
                        .map(str::to_owned)
                })
        });
        Ok(Snapshot {
            rebase_step_subject,
            interactive_rebase,
            stashes,
            repo,
            lists,
            place_id,
            place_label,
            merge_target,
            target_counts,
            remote,
            shelves,
            recent_messages,
        })
    })
}
pub(crate) fn execute(root: &Path, command: Command) -> WtResult<Reply> {
    use vibe_wt::shelf::*;
    match command {
        Command::InspectPush
        | Command::RunPush(..)
        | Command::RunFetch(_)
        | Command::RunPull(..) => super::remote_modal::run_remote_command(root, command),
        Command::LoadThreeWay { rel_path } => vibe_wt::git::audit::without_preview_writes(|| {
            let repo = RepoContext::discover(root)?;
            inspect_three_way_conflict(&repo, root, &rel_path).map(|f| Reply::ThreeWay(Box::new(f)))
        }),
        Command::LoadShelfPreview { shelf_id } => {
            vibe_wt::git::audit::without_preview_writes(|| {
                let repo = RepoContext::discover(root)?;
                let files = inspect_shelf_preview(&repo.git_common_dir, &shelf_id)?;
                Ok(Reply::ShelfPreview { shelf_id, files })
            })
        }
        Command::LoadStashPreview { index } => vibe_wt::git::audit::without_preview_writes(|| {
            let diff = preview_git_stash_diff(root, index)?;
            Ok(Reply::StashPreview { index, diff })
        }),
        Command::SaveConflict {
            rel_path,
            resolution,
        } => {
            save_resolved_conflict(root, &rel_path, resolution)?;
            Ok(Reply::ConflictSaved(rel_path))
        }
        Command::RunShelveSelected {
            selection,
            known_paths,
            title,
            keep_local,
        } => shelve_selected(
            root,
            &selection,
            &known_paths,
            &ShelveSelectedOptions {
                title,
                keep_local,
                dry_run: false,
            },
        )
        .map(Reply::Shelved),
        Command::RunUnshelve {
            shelf_id,
            keep_shelf,
        } => unshelve_selected(
            root,
            &shelf_id,
            &UnshelveSelectedOptions {
                paths: None,
                keep_shelf,
                dry_run: false,
            },
        )
        .map(Reply::Unshelved),
        Command::RunRenameShelf { shelf_id, title } => {
            vibe_wt::shelf::rename_shelf(root, &shelf_id, &title)?;
            Ok(Reply::Mutated)
        }
        Command::RunDeleteShelf { shelf_id } => {
            delete_shelf_safe(root, &shelf_id, false)?;
            Ok(Reply::Mutated)
        }
        Command::RunStashApply { index, pop } => {
            apply_git_stash(root, index, pop, false).map(Reply::StashResult)
        }
        Command::RunStashDrop { index } => {
            drop_git_stash_with_backup(root, index, false).map(Reply::StashResult)
        }
        Command::RunRollback {
            selection,
            known_paths,
        } => rollback_selected_changes(
            root,
            &selection,
            &known_paths,
            &SelectiveRollbackOptions { dry_run: false },
        )
        .map(Reply::RolledBack),
        Command::LoadSnapshot => load(root).map(|s| Reply::Snapshot(Box::new(s))),
        Command::LoadDiff {
            rel_path,
            reveal_secrets,
        } => vibe_wt::git::audit::without_preview_writes(|| {
            let repo = RepoContext::discover(root)?;
            let diff = build_head_to_worktree_diff_view(&repo, root, &rel_path, reveal_secrets)?;
            Ok(Reply::Diff(rel_path, reveal_secrets, diff))
        }),
        Command::LoadDiffAndHunks {
            rel_path,
            old_path,
            reveal_secrets,
        } => vibe_wt::git::audit::without_preview_writes(|| {
            let repo = RepoContext::discover(root)?;
            let mut diff =
                build_head_to_worktree_diff_view(&repo, root, &rel_path, reveal_secrets)?;
            let snapshot = inspect_repo_snapshot(root)?;
            let eligible = snapshot.head_oid.is_some()
                && snapshot.changes.entries.iter().any(|e| {
                    e.rel_path == rel_path
                        && e.kind != ChangeKind::Untracked
                        && !e.is_symlink
                        && !e.is_submodule
                });
            let raw_hunks = if eligible && !diff.is_secret_masked && !diff.is_binary {
                let (base, wt, hunks) =
                    inspect_raw_hunks(&repo, root, Some("HEAD"), old_path.as_deref(), &rel_path)?;
                if base.contains(&0) || wt.contains(&0) {
                    diff.is_binary = true;
                    Vec::new()
                } else {
                    hunks
                }
            } else {
                Vec::new()
            };
            Ok(Reply::DiffAndHunks {
                rel_path,
                reveal_secrets,
                diff,
                raw_hunks,
            })
        }),
        Command::LoadAmendPreview { req_id } => vibe_wt::git::audit::without_preview_writes(|| {
            let repo = RepoContext::discover(root)?;
            Ok(Reply::AmendPreview {
                req_id,
                preview: inspect_last_commit_for_amend(&repo, root)?,
            })
        }),
        Command::RunCommitExt {
            selection,
            known_paths,
            opts,
            expected_amend,
        } => {
            if opts.amend {
                let live = vibe_wt::git::audit::without_preview_writes(|| {
                    let repo = RepoContext::discover(root)?;
                    inspect_last_commit_for_amend(&repo, root)
                })?;
                if expected_amend.as_ref().is_none_or(|expected| {
                    live.head_oid != expected.head_oid
                        || live.pushed_to_refs != expected.pushed_to_refs
                        || live.affected_children != expected.affected_children
                }) {
                    return Err(vibe_wt::WtError::MergePrecondition {
                        reason: "amend preview drifted".into(),
                    });
                }
            }
            commit_selected_changes_ext(root, &selection, &known_paths, &opts)
                .map(Reply::CommittedExt)
        }
        Command::PreviewUndo { req_id } => vibe_wt::git::audit::without_preview_writes(|| {
            vibe_wt::run_undo(
                root,
                &vibe_wt::WtEnv::empty(),
                &vibe_wt::UndoOptions {
                    op_id: None,
                    list: false,
                    dry_run: true,
                },
            )
            .map(|report| Reply::UndoPreview { req_id, report })
        }),
        Command::RunUndo { op_id } => vibe_wt::run_undo(
            root,
            &vibe_wt::WtEnv::empty(),
            &vibe_wt::UndoOptions {
                op_id: Some(op_id),
                list: false,
                dry_run: false,
            },
        )
        .map(Reply::Undone),
        Command::Mutate { place, operation } => {
            let repo = RepoContext::discover(root)?;
            let store = ChangelistStore::new(&repo.git_common_dir);
            match operation {
                Mutation::Create(name) => {
                    store.create(&place, &name)?;
                }
                Mutation::Rename(id, name) => store.rename(&place, &id, &name)?,
                Mutation::Delete(id) => store.delete(&place, &id)?,
                Mutation::Active(id) => store.set_active(&place, &id)?,
                Mutation::Move(id, path) => store.move_paths(&place, &id, &[path])?,
                Mutation::Continue | Mutation::Abort => {
                    use super::super::log::rebase_modal::{halted, owned};
                    use vibe_wt::replay_core::*;
                    let abort = matches!(operation, Mutation::Abort);
                    if let Some(state) = read_interactive_rebase_state(root)? {
                        let invalid = || vibe_wt::WtError::MergePrecondition {
                            reason: "Rebase owner or phase changed".into(),
                        };
                        let state = owned(root, state)?.ok_or_else(invalid)?;
                        match (abort, halted(&state)) {
                            (true, true) => abort_interactive_rebase(root)?,
                            (true, false) => return Err(invalid()),
                            (false, true) => {
                                continue_interactive_rebase(root)?;
                            }
                            (false, false) => {
                                recover_interactive_rebase(root)?;
                            }
                        }
                    } else if abort {
                        abort_in_progress_op(root)?;
                    } else {
                        continue_in_progress_op(root)?;
                    }
                }
                Mutation::AddIgnore {
                    path,
                    local_exclude,
                } => {
                    add_ignore(root, &repo.git_common_dir, &path, local_exclude)?;
                }
            }
            Ok(Reply::Mutated)
        }
    }
}
fn add_ignore(root: &Path, common: &Path, path: &str, local: bool) -> WtResult<()> {
    use std::{
        fs,
        io::{Read, Write},
    };
    let invalid = |reason: &str| vibe_wt::WtError::MergePrecondition {
        reason: reason.into(),
    };
    if path.is_empty()
        || path.contains(['\n', '\r'])
        || Path::new(path).is_absolute()
        || path
            .split('/')
            .any(|p| p.is_empty() || matches!(p, "." | "..") || p.eq_ignore_ascii_case(".git"))
    {
        return Err(invalid("unsafe ignore path"));
    }
    let parent = if local {
        common.join("info")
    } else {
        root.to_path_buf()
    };
    match fs::symlink_metadata(&parent) {
        Ok(m) if m.is_symlink() || !m.is_dir() => return Err(invalid("unsafe ignore parent")),
        Err(e) if local && e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&parent).map_err(|e| invalid(&format!("{}: {e}", parent.display())))?
        }
        Err(e) => return Err(invalid(&format!("{}: {e}", parent.display()))),
        _ => {}
    }
    let target = parent.join(if local { "exclude" } else { ".gitignore" });
    match fs::symlink_metadata(&target) {
        Ok(m) if m.is_symlink() || !m.is_file() => return Err(invalid("unsafe ignore target")),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(invalid(&format!("{}: {e}", target.display())));
        }
        _ => {}
    }
    let mut pattern = String::from("/");
    for ch in path.chars() {
        if matches!(ch, '!' | '#' | '*' | '?' | '[' | ']' | '\\' | ' ') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    let mut options = fs::OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options
        .open(&target)
        .map_err(|e| invalid(&format!("{}: {e}", target.display())))?;
    let mut existing = String::new();
    file.read_to_string(&mut existing)
        .map_err(|e| invalid(&format!("{}: {e}", target.display())))?;
    if !existing.lines().any(|line| line == pattern) {
        let addition = format!(
            "{}{pattern}\n",
            if existing.is_empty() || existing.ends_with('\n') {
                ""
            } else {
                "\n"
            }
        );
        file.write_all(addition.as_bytes())
            .map_err(|e| invalid(&format!("{}: {e}", target.display())))?;
    }
    Ok(())
}

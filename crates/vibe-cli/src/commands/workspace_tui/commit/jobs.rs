#![deny(unsafe_code)]
//! Background repository inspections and mutations for Commit.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod snapshot;
use super::{Arc, AtomicBool, Reply, Snapshot};
pub(crate) use snapshot::load;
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
    ModeCounts,
    Stage(super::staging::StageRequest),
    SwitchMode(super::CommitMode),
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
    Partial(
        super::Partial,
        vibe_wt::WtEnv,
        crate::commands::tg_i18n::UiLang,
    ),
    LoadDiffAndHunks {
        key: Option<super::DiffKey>,
        prefs: super::dv::DiffPrefs,
        show: bool,
        rel_path: String,
        old_path: Option<String>,
        reveal_secrets: bool,
    },
    LoadAmendPreview {
        req_id: u64,
    },
    RunCommitExt {
        exact: bool,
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
// Until the hunk-aware screen lands, project only unambiguous single-owner files.
fn project_lists(view: &mut PlaceChangelists) -> WtResult<()> {
    let mut seen = BTreeSet::new();
    for l in &mut view.lists {
        l.paths = l.owned_paths().into_iter().collect();
        if let Some(path) = l.paths.iter().find(|p| !seen.insert((*p).clone())) {
            return Err(vibe_wt::WtError::InvalidInput {
                field: "Commit".into(),
                reason: format!(
                    "{path} is split across changelists; use vwt changelist or vwt commit --changelist"
                ),
            });
        }
    }
    Ok(())
}
pub(crate) fn execute(root: &Path, command: Command) -> WtResult<Reply> {
    use vibe_wt::shelf::*;
    if matches!(
        &command,
        Command::RunCommitExt { exact: false, .. }
            | Command::RunRollback { .. }
            | Command::Mutate { .. }
            | Command::RunShelveSelected { .. }
            | Command::RunUnshelve { .. }
    ) {
        let repo = RepoContext::discover(root)?;
        let family = FamilyStore::new(&repo.git_common_dir).read()?;
        let place = family.places.values().find(|p| Path::new(&p.path) == root);
        let id =
            place_id::resolve_place_id(root, &repo.git_common_dir, place.map(|p| p.id.as_str()));
        project_lists(
            &mut ChangelistStore::new(&repo.git_common_dir).checkout_place(&id, root, false)?,
        )?;
    }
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
        } => rollback_selected_changes_with_env(
            root,
            &selection,
            &known_paths,
            &SelectiveRollbackOptions { dry_run: false },
            &vibe_wt::WtEnv::from_process(),
        )
        .map(Reply::RolledBack),
        Command::ModeCounts => super::staging::Counts::load(root).map(Reply::ModeCounts),
        Command::Stage(request) => request.run(root),
        Command::SwitchMode(mode) => {
            let repo = RepoContext::discover(root)?;
            if mode == super::CommitMode::Changelists {
                let mut view = load(root)?.lists;
                project_lists(&mut view)?;
            }
            vibe_wt::config::save_git_settings(&repo.git_common_dir, Some(mode))?;
            Ok(Reply::Mutated)
        }
        Command::LoadSnapshot => load(root).map(|s| Reply::Snapshot(Box::new(s))),
        Command::LoadDiff {
            rel_path,
            reveal_secrets,
        } => super::diff_data::load(
            root,
            None,
            rel_path,
            None,
            reveal_secrets,
            Default::default(),
            false,
            true,
        ),
        Command::LoadDiffAndHunks {
            key,
            rel_path,
            old_path,
            reveal_secrets,
            prefs,
            show,
        } => super::diff_data::load(
            root,
            key,
            rel_path,
            old_path,
            reveal_secrets,
            prefs,
            show,
            false,
        ),
        Command::Partial(action, env, lang) => Ok(Reply::Partial(action.run(root, &env), lang)),
        Command::LoadAmendPreview { req_id } => vibe_wt::git::audit::without_preview_writes(|| {
            let repo = RepoContext::discover(root)?;
            Ok(Reply::AmendPreview {
                req_id,
                preview: inspect_last_commit_for_amend(&repo, root)?,
            })
        }),
        Command::RunCommitExt {
            exact,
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
            commit(
                root,
                &selection,
                &known_paths,
                &CommitOptions {
                    selective: opts,
                    commit_exact_index: exact,
                },
            )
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

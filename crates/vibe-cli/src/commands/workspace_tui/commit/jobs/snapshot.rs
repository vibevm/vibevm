#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
pub(crate) fn load(root: &Path) -> WtResult<Snapshot> {
    vibe_wt::git::audit::without_preview_writes(|| {
        let context = RepoContext::discover(root)?;
        let repo = inspect_repo_snapshot(root)?;
        let family = FamilyStore::new(&context.git_common_dir).read()?;
        let place = family
            .places
            .values()
            .find(|p| Path::new(&p.path) == repo.worktree_root);
        let place_id = place_id::resolve_place_id(
            &repo.worktree_root,
            &context.git_common_dir,
            place.map(|p| p.id.as_str()),
        );
        let place_label = place
            .filter(|p| {
                !(p.id == "wt0" && matches!(p.label.as_str(), "main" | "master"))
                    && !family
                        .branches
                        .contains_key(&format!("refs/heads/{}", p.label))
            })
            .map_or_else(|| place_id.clone(), |p| p.label.clone());
        let store = ChangelistStore::new(&context.git_common_dir);
        let mut lists = store.checkout_place(&place_id, &repo.worktree_root, false)?;
        // An implicit Default-only preview needs no ownership write: new
        // changes already project to Default, including after commit undo.
        // Reanchoring publishes the refreshed baseline before file_changes runs.
        // Keep the previous anchors long enough to recognize an inactive edit.
        let prior: std::collections::HashSet<_> = lists
            .anchors
            .iter()
            .map(|a| a.key.clone())
            .chain(lists.lists.iter().flat_map(|l| l.hunks.iter().cloned()))
            .collect();
        let moved = lists.base_head.is_some() && lists.base_head != repo.head_oid;
        let assigned = lists.lists.len() > 1
            && (!lists.anchors.is_empty()
                || lists
                    .lists
                    .iter()
                    .any(|l| !l.paths.is_empty() || !l.hunks.is_empty()));
        if moved
            || assigned
            || !lists.selection.included.is_empty()
            || !lists.selection.excluded.is_empty()
        {
            lists =
                vibe_wt::git_client::reanchor_place(&repo.worktree_root, &store, &place_id)?.place;
        }
        let mode = super::super::staging::mode(&context.git_common_dir)?;
        for (n, list) in lists.lists.iter_mut().enumerate() {
            list.color_slot.get_or_insert((n % 6 + 1) as u8);
            list.paths = list.owned_paths().into_iter().collect();
        }
        let conflicts = conflict_paths(&repo);
        let mut live: BTreeSet<_> = repo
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
        let mut files = if mode == super::super::CommitMode::Changelists {
            super::super::anchors::project(&repo, &place_id, &mut lists, &live)?
        } else {
            Default::default()
        };
        if !moved && !prior.is_empty() {
            let anchored: std::collections::HashSet<_> =
                prior.iter().map(|k| k.path.as_slice()).collect();
            for edit in files.values_mut().flatten() {
                edit.edited_while_inactive |= edit.owner != lists.active_id
                    && anchored.contains(edit.key.anchor.path.as_slice())
                    && !prior.contains(&edit.key.anchor);
            }
        }
        if mode == super::super::CommitMode::Changelists {
            live.extend(
                repo.changes
                    .entries
                    .iter()
                    .filter(|e| {
                        e.kind == ChangeKind::Untracked
                            && !e.is_dir
                            && !conflicts.contains(e.rel_path.as_str())
                            && lists.lists.iter().any(|l| l.paths.contains(&e.rel_path))
                    })
                    .map(|e| e.rel_path.clone()),
            );
        }
        let mut seen = BTreeSet::new();
        for list in &mut lists.lists {
            list.paths.retain(|p| {
                seen.insert(p.clone());
                live.contains(p)
            });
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
                Some(s) => super::super::super::log::rebase_modal::owned(&repo.worktree_root, s)?,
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
            files,
            mode,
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

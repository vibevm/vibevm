#![deny(unsafe_code)]
//! Review one file against one projection, then publish one CL transaction.
use super::*;
use crate::{config::CommitMode, git::audit::without_preview_writes};
use accept_op::{Snapshot, bad, stage_numbers};
use file_changes::{ChangeStage, Projection};
use std::collections::{HashMap, HashSet};

pub use file_changes::ChangeSnapshotRevision as FileChangesRevision;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkListSlice {
    pub list_id: String,
    pub list_name: String,
    pub active: bool,
    pub hunk_keys: Vec<HunkKey>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkAcceptPlan {
    pub mode: CommitMode,
    pub immediate: bool,
    pub eligible_hunks: Vec<HunkKey>,
    pub excluded_ambiguous_count: usize,
    pub list_breakdown: Vec<BulkListSlice>,
    pub is_split_across_lists: bool,
    pub active_list_hunks: Vec<HunkKey>,
    pub message_proposal: AcceptMessageProposal,
    pub file_revision: FileChangesRevision,
}
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum BulkAcceptOutcome {
    Staged {
        path: String,
        hunk_keys: Vec<HunkKey>,
        mode: CommitMode,
        dry_run: bool,
    },
    Committed {
        path: String,
        hunk_keys: Vec<HunkKey>,
        mode: CommitMode,
        message: String,
        message_source: AcceptMessageSource,
        run_hooks: bool,
        #[serde(flatten)]
        report: CommitReport,
    },
}
struct Batch {
    repo: RepoContext,
    root: PathBuf,
    snapshot: Snapshot,
    plan: BulkAcceptPlan,
    run_hooks: bool,
    work: Vec<HunkKey>,
    // HEAD→disk ordinal and the corresponding index→disk ordinals.
    picks: HashMap<HunkKey, (usize, Vec<usize>)>,
}
impl Batch {
    fn load(
        repo_root: &Path,
        place_id: &str,
        path: &str,
        explicit: Option<&Path>,
    ) -> WtResult<Self> {
        without_preview_writes(|| {
            let repo = RepoContext::discover(repo_root)?;
            let root = root(&repo)?;
            if accept_op::accept_place(&repo, &root)? != place_id {
                return Err(bad("wrong changelist place"));
            }
            let (settings_path, prefs) = accept_op::settings(&repo.git_common_dir, explicit)?;
            let Projection {
                file,
                work,
                unstaged,
            } = file_changes::inspect(&root, place_id, path, Some(&settings_path))?;
            let mode = file.mode;
            if mode != prefs.commit_mode {
                return Err(bad("commit mode changed"));
            }
            let lists = if mode == CommitMode::Changelists {
                let view = ChangelistStore::new(&repo.git_common_dir)
                    .checkout_place(place_id, &root, false)?;
                if view.revision != file.revision.store_revision
                    || view.active_id != file.active_list_id
                {
                    return Err(bad("stale list revision"));
                }
                view.lists
            } else {
                vec![]
            };
            let active = lists.iter().find(|l| l.id == file.active_list_id);
            let message_proposal = accept_op::propose(
                &prefs,
                path,
                active.map(|l| (l.name.as_str(), l.comment.as_str())),
            );
            let mut plan = BulkAcceptPlan {
                mode,
                immediate: prefs.accept_commits_immediately,
                eligible_hunks: vec![],
                excluded_ambiguous_count: 0,
                list_breakdown: vec![],
                is_split_across_lists: false,
                active_list_hunks: vec![],
                message_proposal,
                file_revision: file.revision.clone(),
            };
            let mut picks = HashMap::new();
            let positions: HashMap<_, _> = work.iter().enumerate().map(|(i, k)| (k, i)).collect();
            let mut seen = HashSet::new();
            for h in &file.hunks {
                let Some(&i) = positions.get(&h.key) else {
                    plan.excluded_ambiguous_count += 1;
                    continue;
                };
                if !seen.insert(&h.key) || positions.len() != work.len() {
                    return Err(bad("ambiguous hunk key"));
                }
                if h.stage == ChangeStage::Staged {
                    continue;
                }
                let Ok(numbers) = stage_numbers(&file, h, &unstaged) else {
                    plan.excluded_ambiguous_count += 1;
                    continue;
                };
                if numbers.is_empty() {
                    plan.excluded_ambiguous_count += 1;
                    continue;
                }
                if mode == CommitMode::Changelists {
                    let Some(owner) = h.list.as_ref() else {
                        plan.excluded_ambiguous_count += 1;
                        continue;
                    };
                    if !owner.inactive {
                        plan.active_list_hunks.push(h.key.clone());
                    }
                    if let Some(slice) = plan
                        .list_breakdown
                        .iter_mut()
                        .find(|s| s.list_id == owner.id)
                    {
                        slice.hunk_keys.push(h.key.clone())
                    } else {
                        plan.list_breakdown.push(BulkListSlice {
                            list_id: owner.id.clone(),
                            list_name: owner.name.clone(),
                            active: !owner.inactive,
                            hunk_keys: vec![h.key.clone()],
                        });
                    }
                }
                plan.eligible_hunks.push(h.key.clone());
                picks.insert(h.key.clone(), (i, numbers));
            }
            plan.is_split_across_lists = plan.list_breakdown.len() >= 2;
            Ok(Self {
                repo,
                root,
                snapshot: Snapshot {
                    file,
                    settings_path,
                },
                plan,
                work,
                picks,
                run_hooks: prefs.accept_run_hooks,
            })
        })
    }
}

/// Preview saved targets without publishing a changelist projection.
pub fn inspect_accept_all(
    repo_root: &Path,
    place_id: &str,
    path: &str,
    user_settings_path: Option<&Path>,
) -> WtResult<BulkAcceptPlan> {
    Ok(Batch::load(repo_root, place_id, path, user_settings_path)?.plan)
}

/// Resolve targets against the current projection, rechecking it under the index lock.
pub fn accept_hunks_bulk(
    repo_root: &Path,
    place_id: &str,
    path: &str,
    targets: &[HunkTarget],
    options: &AcceptHunkOptions,
) -> WtResult<BulkAcceptOutcome> {
    accept_hunks_bulk_checked(repo_root, place_id, path, targets, options, None)
}

/// Pass the preview revision to also reject edits outside the selected keys since inspection.
pub fn accept_hunks_bulk_checked(
    repo_root: &Path,
    place_id: &str,
    path: &str,
    targets: &[HunkTarget],
    options: &AcceptHunkOptions,
    expected: Option<&FileChangesRevision>,
) -> WtResult<BulkAcceptOutcome> {
    if targets.is_empty() {
        return Err(bad("empty bulk selection"));
    }
    let batch = Batch::load(
        repo_root,
        place_id,
        path,
        options.user_settings_path.as_deref(),
    )?;
    if expected.is_some_and(|e| e != &batch.plan.file_revision) {
        return Err(bad("stale bulk snapshot"));
    }
    let mode = batch.plan.mode;
    let mut hunk_keys = vec![];
    let mut selection = SelectionSet::default();
    let mut hunks = vec![];
    let mut seen = HashSet::new();
    for target in targets {
        let key = match target {
            HunkTarget::Key(k) => k,
            HunkTarget::Number(n) => n
                .checked_sub(1)
                .and_then(|i| batch.work.get(i))
                .ok_or_else(|| bad("invalid HEAD-to-worktree ordinal"))?,
        };
        let (index, numbers) = batch
            .picks
            .get(key)
            .ok_or_else(|| bad("stale, staged or ambiguous HEAD-to-worktree target"))?;
        if !seen.insert(*index) {
            return Err(bad("duplicate hunk"));
        }
        hunk_keys.push(key.clone());
        selection.select_hunk(
            path,
            HunkSelection {
                hunk_index: *index,
                lines: None,
            },
        );
        hunks.extend_from_slice(numbers);
    }
    let path = path.to_owned();
    if !options.immediate_override.unwrap_or(batch.plan.immediate) {
        if !options.dry_run {
            let pick = StageSelection {
                path: path.clone(),
                hunks,
                lines: vec![],
            };
            staging_op::change(&batch.root, &[pick], false, Some(&batch.snapshot))?;
            live::reconcile_after_write(&batch.repo, &batch.root)?;
        }
        return Ok(BulkAcceptOutcome::Staged {
            path,
            hunk_keys,
            mode,
            dry_run: options.dry_run,
        });
    }
    let (message, message_source) = match &options.message {
        Some(m) if m.trim().is_empty() => return Err(bad("empty commit message")),
        Some(m) => (m.clone(), AcceptMessageSource::Explicit),
        None if !options.interactive_tty && !options.dry_run => {
            return Err(WtError::AcceptMessageRequired);
        }
        None => {
            let proposal = batch.plan.message_proposal;
            (proposal.message, proposal.source)
        }
    };
    let run_hooks = options.run_hooks_override.unwrap_or(batch.run_hooks);
    let mut opts = SelectiveCommitOptions::new(&message);
    opts.run_hooks = run_hooks;
    opts.dry_run = options.dry_run;
    let report = commit_op::execute(
        &batch.root,
        &selection,
        std::slice::from_ref(&path),
        &opts,
        false,
        CommitExtFailpoint::None,
        Some(&batch.snapshot),
    )?;
    Ok(BulkAcceptOutcome::Committed {
        path,
        hunk_keys,
        mode,
        message,
        message_source,
        run_hooks,
        report,
    })
}

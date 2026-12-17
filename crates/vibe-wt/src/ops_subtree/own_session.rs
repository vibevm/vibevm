//! Durable state for first-parent replay and terminal cleanup.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{accumulate::precondition as err, *};
use super::{
    accumulate::{branch_ref, git},
    frontier::*,
};
use crate::{
    RepoContext,
    family::*,
    git_client::*,
    shelf::{ShelfRestoreOutcome, ShelfStore},
};
use crate::{WtResult, family::FamilyDocument, git_client::ConflictEntry, ops_journal::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::PathBuf};

pub(super) fn serialize_conflicts<S: serde::Serializer>(
    v: &[ConflictEntry],
    s: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(Some(v.len()))?;
    for e in v {
        seq.serialize_element(&serde_json::json!({"rel_path": e.rel_path, "has_markers": e.has_markers, "marker_lines": e.marker_lines}))?;
    }
    seq.end()
}
pub(super) fn halted_error(r: SubtreeOwnConflictReport) -> crate::WtError {
    err(format!(
        "{} halted: {}; run --continue or --abort",
        r.halted_branch,
        r.conflicts
            .iter()
            .map(|e| e.rel_path.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SubtreeOwnSession {
    pub op_id: String,
    pub idempotency_key: String,
    pub backup_refs: Vec<String>,
    pub phase: OwnPhase,
    pub before_family: FamilyDocument,
    pub selection: SubtreeSelection,
    pub preview: SubtreePreview,
    pub destination: String,
    pub destination_oid: String,
    pub branches: Vec<OwnBranch>,
    pub copy: bool,
    #[serde(default)]
    pub(super) catch_up: bool,
    pub with_uncommitted: bool,
    pub run_hooks: bool,
    pub halted: Option<usize>,
    pub conflict_ready: bool,
    pub halted_worktree: PathBuf,
    pub temp_worktree: bool,
    pub queued_conflicts: Vec<QueuedConflictBranch>,
    pub aborted_worktrees_restored: BTreeSet<String>,
    pub removed_shelves: BTreeSet<String>,
    pub dropping_shelf: Option<String>,
    pub symlinks: Vec<PendingSubtreeSymlinkRecord>,
    pub moved_places: Vec<SubtreePlaceEdgeUndo>,
    pub payload: Option<SubtreeUndoPayload>,
    pub journal_op_id: Option<String>,
    #[serde(default)]
    pub interrupt_at: Option<String>,
}
impl SubtreeOwnSession {
    pub(super) fn prepare_checkout(&mut self, repo: &RepoContext, i: usize) -> WtResult<()> {
        let b = &self.branches[i];
        if !self.copy && !b.mutated {
            if let (Some(p), Some(expected)) = (&b.path, &b.before_fingerprint) {
                if crate::ops_undo::subtree_own::fingerprint(repo, p)? != *expected {
                    return Err(err("worktree drift since shelf capture"));
                }
            }
        }
        self.branches[i].mutated = true;
        write_own_session(&repo.git_common_dir, self)
    }
    pub(super) fn interrupt(&mut self, repo: &RepoContext, at: &str) -> WtResult<()> {
        if self.interrupt_at.as_deref() == Some(at) {
            self.interrupt_at = None;
            write_own_session(&repo.git_common_dir, self)?;
            return Err(err(format!("own replay interrupted at {at}")));
        }
        Ok(())
    }
    pub(super) fn outcome(&self, dry: bool) -> SubtreeReplayOutcome {
        if self.copy {
            SubtreeReplayOutcome::CopyCompleted(SubtreeCopyReport {
                dry_run: dry,
                by: self.selection.by,
                strategy: SubtreeStrategy::Own,
                destination_branch: self.destination.clone(),
                preview: self.preview.clone(),
                journal_op_id: self.journal_op_id.clone(),
                copied: self
                    .branches
                    .iter()
                    .map(|b| {
                        b.copy_entry.clone().unwrap_or(CopiedBranchEntry {
                            source_branch: b.source.name.clone(),
                            new_branch: b.name.clone(),
                            oid: b.tip.clone().unwrap_or_else(|| b.source.tip_oid.clone()),
                            worktree_path: b.path.clone(),
                            place_id: None,
                            slot: None,
                            materialized_symlinks: vec![],
                            copied_uncommitted: vec![],
                        })
                    })
                    .collect(),
            })
        } else {
            SubtreeReplayOutcome::Completed(SubtreeMoveReport {
                dry_run: dry,
                by: self.selection.by,
                strategy: SubtreeStrategy::Own,
                destination_branch: self.destination.clone(),
                preview: self.preview.clone(),
                journal_op_id: self.journal_op_id.clone(),
                moved_places: self.moved_places.clone(),
                backup_refs: self.backup_refs.clone(),
                moved_branches: self
                    .branches
                    .iter()
                    .map(|b| MovedBranchEntry {
                        branch: b.name.clone(),
                        before_oid: b.source.tip_oid.clone(),
                        after_oid: b.tip.clone().unwrap_or_else(|| b.source.tip_oid.clone()),
                        backup_ref: b.backup_ref.clone(),
                        worktree_path: b.path.clone(),
                        materialized_symlinks: self
                            .symlinks
                            .iter()
                            .filter(|s| b.path.as_ref() == Some(&s.wt_root))
                            .map(|s| s.rel_path.clone())
                            .collect(),
                    })
                    .collect(),
            })
        }
    }
    pub(super) fn remove_temp(&mut self, repo: &RepoContext) -> WtResult<()> {
        if self.temp_worktree {
            if repo
                .list_worktrees()?
                .iter()
                .any(|w| w.path == self.halted_worktree)
            {
                repo.git_checked(
                    &repo.git_common_dir,
                    &[
                        "worktree",
                        "remove",
                        "--force",
                        &self.halted_worktree.to_string_lossy(),
                    ],
                )?;
            } else if super::symlink::metadata(&self.halted_worktree)?.is_some() {
                return Err(err("unregistered conflict worktree remains"));
            }
            self.temp_worktree = false;
        }
        Ok(())
    }
    pub(super) fn cleanup(&mut self, repo: &RepoContext) -> WtResult<()> {
        if !matches!(
            self.phase,
            OwnPhase::CommittedCleanup | OwnPhase::AbortedCleanup
        ) {
            return Err(err("cleanup before terminal state"));
        }
        let c = &repo.git_common_dir;
        write_own_session(c, self)?;
        let store = ShelfStore::new(c);
        for b in self.branches.clone() {
            let Some(sid) = b.shelf else {
                continue;
            };
            if b.restore_conflicted || self.removed_shelves.contains(&sid) {
                continue;
            }
            let was_dropping = self.dropping_shelf.as_deref() == Some(&sid);
            self.dropping_shelf = Some(sid.clone());
            write_own_session(c, self)?;
            match std::fs::symlink_metadata(store.shelves_dir().join(&sid)) {
                Ok(_) => store.drop_shelf(repo, &sid)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && was_dropping => {
                    if crate::ops_merge::resolve_ref_commit(repo, &format!("refs/vwt/shelf/{sid}"))?
                        .is_some()
                    {
                        return Err(err("missing shelf still has GC pin"));
                    }
                }
                Err(e) => return Err(crate::WtError::io(store.shelves_dir().join(&sid), e)),
            }
            self.interrupt(repo, "after-shelf-drop")?;
            self.removed_shelves.insert(sid);
            self.dropping_shelf = None;
            write_own_session(c, self)?;
        }
        self.remove_temp(repo)?;
        clear_own_session(c)
    }
    fn restore(&mut self, repo: &RepoContext, i: usize, p: &std::path::Path) -> WtResult<()> {
        let Some(sid) = self.branches[i].shelf.clone() else {
            return Ok(());
        };
        match ShelfStore::new(&repo.git_common_dir).unshelve_to_worktree(repo, p, &sid, false)? {
            ShelfRestoreOutcome::Applied { .. } => {
                self.branches[i].dirty_fingerprint =
                    Some(crate::ops_undo::subtree_own::fingerprint(repo, p)?);
            }
            ShelfRestoreOutcome::Conflicted { .. } => self.branches[i].restore_conflicted = true,
        }
        self.branches[i].restored = true;
        write_own_session(&repo.git_common_dir, self)
    }
    pub(super) fn finalize(&mut self, repo: &RepoContext) -> WtResult<SubtreeReplayOutcome> {
        if !self.branches.iter().all(|b| b.done) {
            return Err(err("unfinished own replay"));
        }
        let c = &repo.git_common_dir;
        self.phase = OwnPhase::Publishing;
        write_own_session(c, self)?;
        let roots = parent_roots(&self.before_family, &self.selection);
        for i in 0..self.branches.len() {
            let b = self.branches[i].clone();
            let tip = b.tip.as_ref().ok_or_else(|| err("missing replay tip"))?;
            if b.published {
                continue;
            }
            self.prepare_checkout(repo, i)?;
            let current = crate::ops_merge::resolve_ref_commit(repo, &branch_ref(&b.name))?;
            if self.copy {
                if current.is_none() {
                    git(repo, &["update-ref", &branch_ref(&b.name), tip, ""])?;
                } else if current.as_ref() != Some(tip) {
                    return Err(err("copy ref drift"));
                }
                if let Some(p) = &b.path {
                    if !repo
                        .list_worktrees()?
                        .iter()
                        .any(|w| &w.path == p && w.branch.as_deref() == Some(&b.name))
                    {
                        let paths = repo
                            .list_worktrees()?
                            .into_iter()
                            .map(|w| w.path)
                            .collect::<Vec<_>>();
                        let slot = crate::slots::SlotAllocator::new(c, &repo.repo_name, 100)
                            .allocate(p, &b.name, false, &paths)?;
                        self.branches[i].copy_entry = Some(CopiedBranchEntry {
                            source_branch: b.source.name.clone(),
                            new_branch: b.name.clone(),
                            oid: tip.clone(),
                            worktree_path: Some(p.clone()),
                            place_id: None,
                            slot: Some(slot.slot),
                            materialized_symlinks: vec![],
                            copied_uncommitted: vec![],
                        });
                        write_own_session(c, self)?;
                        let path = p.to_string_lossy();
                        let mut args = vec!["worktree", "add", &path, &b.name];
                        if !self.run_hooks {
                            args.splice(0..0, ["-c", "core.hooksPath=/dev/null"]);
                        }
                        repo.git_checked(c, &args)?;
                    }
                }
            } else {
                if current.as_ref() != Some(&b.source.tip_oid) && current.as_ref() != Some(tip) {
                    return Err(err("move ref drift"));
                }
                if let Some(p) = &b.path {
                    repo.git_checked(p, &["update-ref", "--no-deref", "HEAD", &b.source.tip_oid])?;
                    crate::ops_undo::subtree_own::clear_checkout(repo, p, tip)?;
                    repo.git_checked(p, &["symbolic-ref", "HEAD", &branch_ref(&b.name)])?;
                }
                if current.as_ref() != Some(tip) {
                    git(
                        repo,
                        &["update-ref", &branch_ref(&b.name), tip, &b.source.tip_oid],
                    )?;
                }
            }
            if let Some(p) = &b.path {
                let mut ledger = self.symlinks.clone();
                let links = super::symlink::materialize_parent_symlinks(
                    p,
                    None,
                    &roots,
                    false,
                    SubtreeOpFailpoint::None,
                    &mut ledger,
                    |l| {
                        self.symlinks = l.to_vec();
                        write_own_session(c, self)
                    },
                )?;
                if let Some(e) = &mut self.branches[i].copy_entry {
                    e.materialized_symlinks = links;
                }
                self.restore(repo, i, p)?;
            }
            self.branches[i].published = true;
            write_own_session(c, self)?;
        }
        let mut after = self.before_family.clone();
        let dst = branch_ref(&self.destination);
        ensure_destination(&mut after, &dst, &self.destination_oid);
        for i in 0..self.branches.len() {
            let b = self.branches[i].clone();
            let tip = b.tip.clone().ok_or_else(|| err("missing final tip"))?;
            let parent = b
                .source
                .logical_parent
                .as_ref()
                .and_then(|p| self.branches.iter().find(|q| &q.source.full_ref == p))
                .map(|q| branch_ref(&q.name))
                .unwrap_or_else(|| dst.clone());
            let parent_place = destination_place(&after, &parent);
            let mut r = self.before_family.branches[&b.source.full_ref].clone();
            r.full_ref = branch_ref(&b.name);
            r.name = b.name.clone();
            r.last_tip = Some(tip.clone());
            r.logical_parent = Some(parent.clone());
            r.merge_target = Some(parent);
            r.fork_frontier = vec![b.base.clone().ok_or_else(|| err("missing replay base"))?];
            r.fork_confidence = ForkConfidence::Rewritten;
            if b.restore_conflicted {
                r.shelf_id = b.shelf.clone();
            }
            if self.copy {
                let place = if let Some(p) = &b.path {
                    Some(add_place(
                        repo,
                        &mut after,
                        p,
                        &b.name,
                        &tip,
                        parent_place.clone(),
                    )?)
                } else {
                    None
                };
                let mut entry = b.copy_entry.clone().unwrap_or(CopiedBranchEntry {
                    source_branch: b.source.name.clone(),
                    new_branch: b.name.clone(),
                    oid: tip.clone(),
                    worktree_path: b.path.clone(),
                    place_id: None,
                    slot: None,
                    materialized_symlinks: vec![],
                    copied_uncommitted: vec![],
                });
                entry.place_id = place.clone();
                self.branches[i].copy_entry = Some(entry);
                r.home = if let Some(id) = place {
                    BranchHome::Active { place_id: id }
                } else if let Some(id) = parent_place {
                    BranchHome::Deferred { place_id: id }
                } else {
                    BranchHome::Shelved
                };
                if !b.restore_conflicted {
                    r.shelf_id = None;
                }
            } else if let Some(p) = b
                .source
                .place_id
                .as_ref()
                .and_then(|id| after.places.get_mut(id))
            {
                if p.attachment.attached_branch() == Some(&b.name) {
                    p.head_cursor = Some(HeadCursor {
                        head_oid: Some(tip),
                        attached_branch: Some(b.name.clone()),
                        reflog_tip_entry: None,
                    });
                }
            }
            after.branches.insert(r.full_ref.clone(), r);
        }
        if !self.copy {
            for edge in &self.moved_places {
                let p = after
                    .places
                    .get_mut(&edge.place_id)
                    .ok_or_else(|| err("missing moved place"))?;
                p.parent_place = edge.after_parent_place.clone();
            }
        }
        after.sync_legacy_nodes();
        after.validate()?;
        FamilyStore::new(c).change(|d| {
            if !semantic(d, &self.before_family) && !semantic(d, &after) {
                return Err(err("family drift during own finalization"));
            }
            d.places = after.places.clone();
            d.branches = after.branches.clone();
            d.next_id = d.next_id.max(after.next_id);
            d.sync_legacy_nodes();
            Ok(())
        })?;
        let strategy = if self.catch_up {
            "own, catch-up"
        } else {
            "own"
        };
        if self.payload.is_none() {
            self.payload = Some(if self.copy {
                SubtreeUndoPayload::Copy {
                    target_branch: self.destination.clone(),
                    strategy: strategy.into(),
                    copied: self
                        .branches
                        .iter()
                        .map(|b| {
                            let e = b.copy_entry.as_ref();
                            SubtreeCopiedBranchUndo {
                                branch: b.name.clone(),
                                created_oid: b.tip.clone().unwrap_or_default(),
                                worktree_path: b.path.clone(),
                                place_id: e.and_then(|e| e.place_id.clone()),
                                slot: e.and_then(|e| e.slot),
                            }
                        })
                        .collect(),
                }
            } else {
                SubtreeUndoPayload::Move {
                    target_branch: self.destination.clone(),
                    strategy: strategy.into(),
                    moved_places: self.moved_places.clone(),
                    moved_branches: self
                        .branches
                        .iter()
                        .map(|b| SubtreeBranchMoveUndo {
                            branch: b.name.clone(),
                            before_oid: b.source.tip_oid.clone(),
                            after_oid: b.tip.clone().unwrap_or_default(),
                            backup_ref: b.backup_ref.clone(),
                            before_logical_parent: b.source.logical_parent.clone(),
                            before_merge_target: b.source.merge_target.clone(),
                            before_fork_frontier: b.source.fork_frontier.clone(),
                            before_fork_confidence: Some(b.source.fork_confidence.clone()),
                            restored_dirty_fingerprint: b.dirty_fingerprint.clone(),
                            worktree_path: b.path.clone(),
                        })
                        .collect(),
                }
            });
            write_own_session(c, self)?;
        }
        let root = self
            .branches
            .first()
            .map(|b| b.source.name.as_str())
            .unwrap_or("subtree");
        let id = writers::record_subtree_journal_idempotent(
            c,
            if self.copy {
                JournalVerb::SubtreeCopy
            } else {
                JournalVerb::SubtreeMove
            },
            self.idempotency_key.clone(),
            format!(
                "{} {root} onto {} ({strategy})",
                if self.copy { "copied" } else { "moved" },
                self.destination
            ),
            self.payload.clone().ok_or_else(|| err("missing payload"))?,
            self.backup_refs.clone(),
            None,
            || Ok(()),
        )?;
        self.interrupt(repo, "after-journal-append")?;
        self.journal_op_id = Some(id);
        self.phase = OwnPhase::CommittedCleanup;
        write_own_session(c, self)?;
        self.cleanup(repo)?;
        Ok(self.outcome(false))
    }
    pub(super) fn rollback(&mut self, repo: &RepoContext) -> WtResult<()> {
        let c = &repo.git_common_dir;
        self.phase = OwnPhase::Aborting;
        write_own_session(c, self)?;
        if self.halted.is_some()
            && self.halted_worktree.exists()
            && ConflictSet::inspect(repo, &self.halted_worktree)?
                .in_progress
                .is_some()
        {
            crate::git_client::abort_in_progress_op_with_held_lease(&self.halted_worktree)?;
        }
        self.remove_temp(repo)?;
        if !self.copy {
            for link in self.symlinks.iter().rev() {
                super::symlink::rollback_materialized_symlink_record(link)?;
            }
        }
        for i in 0..self.branches.len() {
            let b = self.branches[i].clone();
            if !b.captured || self.aborted_worktrees_restored.contains(&b.name) {
                continue;
            }
            self.prepare_checkout(repo, i)?;
            if self.copy {
                if let Some(p) = &b.path {
                    if repo
                        .list_worktrees()?
                        .iter()
                        .any(|w| &w.path == p && w.branch.as_deref() == Some(&b.name))
                    {
                        repo.git_checked(
                            c,
                            &["worktree", "remove", "--force", &p.to_string_lossy()],
                        )?;
                    }
                    crate::slots::SlotAllocator::new(c, &repo.repo_name, 100).release(p)?;
                }
                if let Some(cur) = crate::ops_merge::resolve_ref_commit(repo, &branch_ref(&b.name))?
                {
                    if Some(&cur) != b.tip.as_ref() {
                        return Err(err("copy ref drift during abort"));
                    }
                    git(repo, &["update-ref", "-d", &branch_ref(&b.name), &cur])?;
                }
            } else {
                let cur = accumulate::live(repo, &b.name)?;
                if cur != b.source.tip_oid && Some(&cur) != b.tip.as_ref() {
                    return Err(err("move ref drift during abort"));
                }
                if let Some(p) = &b.path {
                    repo.git_checked(p, &["update-ref", "--no-deref", "HEAD", &b.source.tip_oid])?;
                    crate::ops_undo::subtree_own::clear_checkout(repo, p, &b.source.tip_oid)?;
                    repo.git_checked(p, &["symbolic-ref", "HEAD", &branch_ref(&b.name)])?;
                }
                git(
                    repo,
                    &["update-ref", &branch_ref(&b.name), &b.source.tip_oid, &cur],
                )?;
                if let Some(p) = &b.path {
                    self.restore(repo, i, p)?;
                }
            }
            self.aborted_worktrees_restored.insert(b.name);
            write_own_session(c, self)?;
            self.interrupt(repo, "after-abort-branch")?;
        }
        FamilyStore::new(c).change(|d| {
            d.places = self.before_family.places.clone();
            d.branches = self.before_family.branches.clone();
            for b in &self.branches {
                if b.restore_conflicted && !self.copy {
                    d.branches
                        .get_mut(&b.source.full_ref)
                        .ok_or_else(|| err("missing restored branch"))?
                        .shelf_id = b.shelf.clone();
                }
            }
            d.sync_legacy_nodes();
            d.validate()
        })?;
        self.phase = OwnPhase::AbortedCleanup;
        write_own_session(c, self)?;
        self.cleanup(repo)
    }
}

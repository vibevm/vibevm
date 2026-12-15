specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    accumulate::{branch_ref, git, precondition as err},
    frontier::*,
    symlink::materialize_parent_symlinks,
    *,
};
use crate::{RepoContext, WtEnv, WtResult, family::*, ops_journal::*};
use SubtreeOpFailpoint as F;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
/// Move lineage, optionally rewriting owned history.
/// ```
/// assert!(vibe_wt::ops_subtree::SubtreeMoveOptions::default().descendants_together);
/// ```
#[derive(Debug, Clone)]
pub struct SubtreeMoveOptions {
    pub selector: String,
    pub to: String,
    pub by: SubtreeBy,
    pub strategy: SubtreeStrategy,
    pub descendants_together: bool,
    pub include_dependents: bool,
    pub dry_run: bool,
}
impl Default for SubtreeMoveOptions {
    fn default() -> Self {
        Self {
            selector: String::new(),
            to: String::new(),
            by: SubtreeBy::Place,
            strategy: SubtreeStrategy::AsIs,
            descendants_together: true,
            include_dependents: false,
            dry_run: false,
        }
    }
}
/// A moved branch, its backup, and the links it now owns.
/// ```
/// use vibe_wt::ops_subtree::MovedBranchEntry;
/// ```
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct MovedBranchEntry {
    pub branch: String,
    pub before_oid: String,
    pub after_oid: String,
    pub backup_ref: Option<String>,
    pub worktree_path: Option<PathBuf>,
    pub materialized_symlinks: Vec<PathBuf>,
}
/// Preview or one durable subtree move.
/// ```
/// use vibe_wt::ops_subtree::SubtreeMoveReport;
/// ```
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct SubtreeMoveReport {
    pub dry_run: bool,
    pub by: SubtreeBy,
    pub strategy: SubtreeStrategy,
    pub destination_branch: String,
    pub preview: SubtreePreview,
    pub moved_branches: Vec<MovedBranchEntry>,
    pub moved_places: Vec<SubtreePlaceEdgeUndo>,
    pub backup_refs: Vec<String>,
    pub journal_op_id: Option<String>,
}
/// Move with no injected failures.
/// ```
/// let _ = vibe_wt::ops_subtree::run_subtree_move;
/// ```
pub fn run_subtree_move(
    cwd: &Path,
    env: &WtEnv,
    opts: &SubtreeMoveOptions,
) -> WtResult<SubtreeMoveReport> {
    run_subtree_move_with_failpoint(cwd, env, opts, F::None)
}
/// Move with a deterministic interruption for recovery verification.
/// ```
/// let _ = vibe_wt::ops_subtree::run_subtree_move_with_failpoint;
/// ```
pub fn run_subtree_move_with_failpoint(
    cwd: &Path,
    env: &WtEnv,
    opts: &SubtreeMoveOptions,
    fp: F,
) -> WtResult<SubtreeMoveReport> {
    if opts.strategy == SubtreeStrategy::Own {
        return match run_subtree_move_with_catch_up(
            cwd,
            env,
            &SubtreeCatchUpOptions {
                base: opts.clone(),
                catch_up: false,
            },
        )? {
            SubtreeReplayOutcome::Completed(r) => Ok(r),
            SubtreeReplayOutcome::HaltedOnConflict(r) => Err(own_session::halted_error(r)),
            _ => Err(err("unexpected replay outcome")),
        };
    }
    if opts.dry_run {
        return crate::git::audit::without_preview_writes(|| run(cwd, env, opts, fp));
    }
    run(cwd, env, opts, fp)
}
fn run(cwd: &Path, _env: &WtEnv, o: &SubtreeMoveOptions, fp: F) -> WtResult<SubtreeMoveReport> {
    let (repo, doc, s, preview, roots, active, destination_oid, guard_paths) =
        crate::git::audit::without_preview_writes(|| {
            let repo = RepoContext::discover(cwd)?;
            let c = &repo.git_common_dir;
            pending(&repo)?;
            let doc = FamilyStore::new(c).read()?;
            let mut s = resolve_subtree_selection(
                &repo,
                &doc,
                &o.selector,
                o.by,
                &o.to,
                o.include_dependents,
            )?;
            if !o.descendants_together {
                if o.strategy == SubtreeStrategy::Accumulate && s.branches.len() > 1 {
                    return Err(err("accumulate requires descendants together"));
                }
                let root = if o.by == SubtreeBy::Branch {
                    s.root_id.clone()
                } else {
                    branch_ref(
                        doc.places[&s.root_id]
                            .attachment
                            .attached_branch()
                            .ok_or_else(|| err("root has no active branch"))?,
                    )
                };
                for b in &s.branches {
                    if b.full_ref != root && b.logical_parent.as_ref() == Some(&root) {
                        s.external_dependents.push(ExternalDependentBranch {
                            full_ref: b.full_ref.clone(),
                            name: b.name.clone(),
                            parent_in_subtree: root.clone(),
                        });
                    }
                }
                s.branches.retain(|b| b.full_ref == root);
                s.places.retain(|p| {
                    p.place_id == s.root_id
                        || p.attached_branch
                            .as_ref()
                            .is_some_and(|b| branch_ref(b) == root)
                });
            }
            let preview = build_subtree_preview(&repo, &doc, &s, &o.to, o.strategy)?;
            let roots = parent_roots(&doc, &s);
            let active = active(&repo)?;
            let destination_oid = accumulate::live(&repo, &o.to)?;
            let mut guard_paths: Vec<_> = s
                .branches
                .iter()
                .filter_map(|b| active.get(&b.name).cloned())
                .collect();
            guard_paths.extend(s.places.iter().map(|p| p.path.clone()));
            guard_paths.sort();
            guard_paths.dedup();
            for p in &guard_paths {
                crate::lease::ensure_unleased_strict_readonly(c, p, "subtree move")?;
            }
            Ok((
                repo,
                doc,
                s,
                preview,
                roots,
                active,
                destination_oid,
                guard_paths,
            ))
        })?;
    let c = &repo.git_common_dir;
    let store = FamilyStore::new(c);
    let mut moved_branches: Vec<_> = s
        .branches
        .iter()
        .map(|b| MovedBranchEntry {
            branch: b.name.clone(),
            before_oid: b.tip_oid.clone(),
            after_oid: b.tip_oid.clone(),
            backup_ref: None,
            worktree_path: active.get(&b.name).cloned(),
            materialized_symlinks: vec![],
        })
        .collect();
    let mut frontiers = BTreeMap::new();
    if o.strategy == SubtreeStrategy::Accumulate {
        let plan = plan_accumulate_rewrite(&repo, &s, &o.to, o.dry_run)?;
        for e in &mut moved_branches {
            e.after_oid = plan
                .rewritten_tips
                .iter()
                .find(|t| t.name == e.branch)
                .ok_or_else(|| err("incomplete subtree operation state"))?
                .new_tip_oid
                .clone();
            if !o.dry_run
                && git(&repo, &["rev-parse", &format!("{}^{{tree}}", e.before_oid)])?
                    != git(&repo, &["rev-parse", &format!("{}^{{tree}}", e.after_oid)])?
            {
                return Err(err("rewrite changed checkout tree"));
            }
        }
        if !o.dry_run {
            frontiers = compute_rewritten_frontiers(&repo, &s, &plan)?;
        }
    }
    let dst = branch_ref(&o.to);
    let parent = destination_place(&doc, &dst);
    let moved_places: Vec<_> = s
        .places
        .iter()
        .filter(|p| {
            !p.parent_place
                .as_ref()
                .is_some_and(|id| s.places.iter().any(|q| &q.place_id == id))
        })
        .map(|p| SubtreePlaceEdgeUndo {
            place_id: p.place_id.clone(),
            before_parent_place: p.parent_place.clone(),
            after_parent_place: parent.clone(),
        })
        .collect();
    for e in &mut moved_branches {
        if let Some(p) = &e.worktree_path {
            e.materialized_symlinks =
                materialize_parent_symlinks(p, None, &roots, true, fp, &mut vec![], |_| Ok(()))?;
        }
    }
    if o.dry_run {
        return Ok(SubtreeMoveReport {
            dry_run: true,
            by: o.by,
            strategy: o.strategy,
            destination_branch: o.to.clone(),
            preview,
            moved_branches,
            moved_places,
            backup_refs: vec![],
            journal_op_id: None,
        });
    }
    if fp == F::PauseAfterPreflightBeforeLease {
        // A per-repository file barrier lets an external test process insert recovery intent.
        let ready = c.join("subtree-preflight-ready");
        std::fs::write(&ready, b"ready").map_err(|e| crate::WtError::io(&ready, e))?;
        let resume = c.join("subtree-preflight-resume");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while super::symlink::metadata(&resume)?.is_none() {
            if std::time::Instant::now() >= deadline {
                return Err(err("preflight barrier timed out"));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let _lease = crate::ops_promote::journal::lease(c)?;
    pending(&repo)?;
    recheck(&repo, &s, &o.to, &destination_oid, &active)?;
    let _guards = guard_paths
        .iter()
        .map(|p| crate::lease::acquire_mutation_lease_guard(c, p, "subtree move"))
        .collect::<WtResult<Vec<_>>>()?;
    let _backups = writers::InFlightBackupScope::enter(c)?;
    ensure_initialized(c)?;
    let before = store.read()?;
    if !semantic(&doc, &before) {
        return Err(err("family changed during move preflight"));
    }
    let mut m = marker(before.clone(), SubtreeUndoRecoveryKind::Move);
    for e in &mut moved_branches {
        if e.before_oid != e.after_oid {
            let b = backup_refs::create_unified_backup_ref_at_common(c, &e.branch, &e.before_oid)?;
            m.backup_refs.push(b.clone());
            e.backup_ref = Some(b);
        }
        m.refs.push(PendingSubtreeRefRecord {
            branch: e.branch.clone(),
            before_oid: Some(e.before_oid.clone()),
            after_oid: e.after_oid.clone(),
            rollback_done: false,
        });
    }
    write_pending_subtree_op(c, &m)?;
    let result = (|| {
        for e in &mut moved_branches {
            if e.before_oid != e.after_oid {
                git(
                    &repo,
                    &[
                        "update-ref",
                        &branch_ref(&e.branch),
                        &e.after_oid,
                        &e.before_oid,
                    ],
                )?;
                stop(fp, F::CrashAfterMoveRefCasBeforeMarkerPersist)?;
                stop(fp, F::AfterFirstMoveRefCas)?;
            }
            if let Some(p) = &e.worktree_path {
                let mut ledger = m.symlinks.clone();
                e.materialized_symlinks =
                    materialize_parent_symlinks(p, None, &roots, false, fp, &mut ledger, |l| {
                        m.symlinks = l.to_vec();
                        write_pending_subtree_op(c, &m)
                    })?;
            }
        }
        let mut after = before.clone();
        ensure_destination(&mut after, &dst, &destination_oid);
        for b in &s.branches {
            let e = moved_branches
                .iter()
                .find(|e| e.branch == b.name)
                .ok_or_else(|| err("incomplete subtree operation state"))?;
            let r = after
                .branches
                .get_mut(&b.full_ref)
                .ok_or_else(|| err("missing branch record"))?;
            if !b
                .logical_parent
                .as_ref()
                .is_some_and(|p| s.branches.iter().any(|q| &q.full_ref == p))
            {
                r.logical_parent = Some(dst.clone());
                r.merge_target = Some(dst.clone());
            }
            r.last_tip = Some(e.after_oid.clone());
            if let Some(f) = frontiers.get(&b.full_ref) {
                r.fork_frontier = f.clone();
                r.fork_confidence = ForkConfidence::Rewritten;
            }
            if let Some(id) = &b.place_id
                && let Some(p) = after.places.get_mut(id)
                && p.attachment.attached_branch() == Some(&b.name)
            {
                p.head_cursor = Some(HeadCursor {
                    head_oid: Some(e.after_oid.clone()),
                    attached_branch: Some(b.name.clone()),
                    reflog_tip_entry: None,
                });
            }
        }
        for edge in &moved_places {
            let p = after
                .places
                .get_mut(&edge.place_id)
                .ok_or_else(|| err("incomplete subtree operation state"))?;
            p.reparented_from = p.parent_place.clone();
            p.parent_place = edge.after_parent_place.clone();
        }
        publish(&repo, &mut m, after, fp)?;
        let payload = SubtreeUndoPayload::Move {
            target_branch: o.to.clone(),
            strategy: format!("{:?}", o.strategy),
            moved_places: moved_places.clone(),
            moved_branches: s
                .branches
                .iter()
                .zip(&moved_branches)
                .map(|(b, e)| {
                    Ok(SubtreeBranchMoveUndo {
                        branch: e.branch.clone(),
                        before_oid: e.before_oid.clone(),
                        after_oid: e.after_oid.clone(),
                        backup_ref: e.backup_ref.clone(),
                        before_logical_parent: b.logical_parent.clone(),
                        before_merge_target: b.merge_target.clone(),
                        before_fork_frontier: b.fork_frontier.clone(),
                        before_fork_confidence: Some(b.fork_confidence.clone()),
                        restored_dirty_fingerprint: if let Some(p) = e.worktree_path.as_deref()
                            && e.materialized_symlinks.is_empty()
                            && !repo
                                .git(p, &["status", "--porcelain=v1", "-z"])?
                                .stdout
                                .is_empty()
                        {
                            Some(crate::ops_undo::subtree_own::fingerprint(&repo, p)?)
                        } else {
                            None
                        },
                        worktree_path: e.worktree_path.clone(),
                    })
                })
                .collect::<WtResult<Vec<_>>>()?,
        };
        journal(
            &repo,
            &m,
            payload,
            s.branches
                .first()
                .map(|b| b.name.as_str())
                .unwrap_or("subtree"),
            fp,
        )
    })();
    let id = finish(&repo, &mut m, result, fp)?;
    Ok(SubtreeMoveReport {
        dry_run: false,
        by: o.by,
        strategy: o.strategy,
        destination_branch: o.to.clone(),
        preview,
        moved_branches,
        moved_places,
        backup_refs: m.backup_refs,
        journal_op_id: Some(id),
    })
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    accumulate::{branch_ref, git, precondition as err},
    frontier::*,
    symlink::*,
    *,
};
use crate::{RepoContext, WtEnv, WtError, WtResult, family::*, ops_journal::*};
use SubtreeOpFailpoint as F;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
/// Copy a selected physical or logical subtree.
/// ```
/// assert!(!vibe_wt::ops_subtree::SubtreeCopyOptions::default().run_hooks);
/// ```
#[derive(Debug, Clone)]
pub struct SubtreeCopyOptions {
    pub selector: String,
    pub to: String,
    pub by: SubtreeBy,
    pub strategy: SubtreeStrategy,
    pub name_template: String,
    pub create_worktrees: bool,
    pub with_uncommitted: bool,
    pub all_living_branches: bool,
    pub include_dependents: bool,
    pub run_hooks: bool,
    pub dry_run: bool,
}
impl Default for SubtreeCopyOptions {
    fn default() -> Self {
        Self {
            selector: String::new(),
            to: String::new(),
            by: SubtreeBy::Place,
            strategy: SubtreeStrategy::AsIs,
            name_template: "{name}-copy".into(),
            create_worktrees: false,
            with_uncommitted: false,
            all_living_branches: false,
            include_dependents: false,
            run_hooks: false,
            dry_run: false,
        }
    }
}
/// One independent copied branch and optional checkout.
/// ```
/// use vibe_wt::ops_subtree::CopiedBranchEntry;
/// ```
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct CopiedBranchEntry {
    pub source_branch: String,
    pub new_branch: String,
    pub oid: String,
    pub worktree_path: Option<PathBuf>,
    pub place_id: Option<String>,
    pub slot: Option<u32>,
    pub materialized_symlinks: Vec<PathBuf>,
    pub copied_uncommitted: Vec<PathBuf>,
}
/// Complete preview or one journaled copy operation.
/// ```
/// use vibe_wt::ops_subtree::SubtreeCopyReport;
/// ```
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct SubtreeCopyReport {
    pub dry_run: bool,
    pub by: SubtreeBy,
    pub strategy: SubtreeStrategy,
    pub destination_branch: String,
    pub preview: SubtreePreview,
    pub copied: Vec<CopiedBranchEntry>,
    pub journal_op_id: Option<String>,
}
/// Copy with no injected failures.
/// ```
/// let _ = vibe_wt::ops_subtree::run_subtree_copy;
/// ```
pub fn run_subtree_copy(
    cwd: &Path,
    env: &WtEnv,
    opts: &SubtreeCopyOptions,
) -> WtResult<SubtreeCopyReport> {
    run_subtree_copy_with_failpoint(cwd, env, opts, F::None)
}
/// Copy with a deterministic interruption for recovery verification.
/// ```
/// let _ = vibe_wt::ops_subtree::run_subtree_copy_with_failpoint;
/// ```
pub fn run_subtree_copy_with_failpoint(
    cwd: &Path,
    env: &WtEnv,
    opts: &SubtreeCopyOptions,
    fp: F,
) -> WtResult<SubtreeCopyReport> {
    if opts.strategy == SubtreeStrategy::Own {
        return match run_subtree_copy_own_outcome(cwd, env, opts)? {
            SubtreeReplayOutcome::CopyCompleted(r) => Ok(r),
            SubtreeReplayOutcome::HaltedOnConflict(r) => Err(own_session::halted_error(r)),
            _ => Err(err("unexpected replay outcome")),
        };
    }
    if opts.dry_run {
        return crate::git::audit::without_preview_writes(|| run(cwd, env, opts, fp));
    }
    run(cwd, env, opts, fp)
}
fn run(cwd: &Path, _env: &WtEnv, o: &SubtreeCopyOptions, fp: F) -> WtResult<SubtreeCopyReport> {
    let repo = RepoContext::discover(cwd)?;
    let c = &repo.git_common_dir;
    pending(&repo)?;
    let store = FamilyStore::new(c);
    let doc = store.read()?;
    let s = resolve_subtree_selection(&repo, &doc, &o.selector, o.by, &o.to, o.include_dependents)?;
    let preview = build_subtree_preview(&repo, &doc, &s, &o.to, o.strategy)?;
    let dst = branch_ref(&o.to);
    let active = active(&repo)?;
    let destination_oid = accumulate::live(&repo, &o.to)?;
    let roots = parent_roots(&doc, &s);
    let template = if o.name_template.is_empty() {
        "{name}-copy"
    } else {
        &o.name_template
    };
    if s.branches.len() > 1 && !template.contains("{name}") {
        return Err(err("multi-branch copy requires {name}"));
    }
    let mut names = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut copied = vec![];
    for b in &s.branches {
        let name = template.replace("{name}", &b.name);
        git(&repo, &["check-ref-format", "--branch", &name])?;
        if !names.insert(name.clone())
            || crate::ops_merge::resolve_ref_commit(&repo, &branch_ref(&name))?.is_some()
        {
            return Err(err("duplicate or existing copy branch"));
        }
        let wt = if o.all_living_branches || (o.create_worktrees && active.contains_key(&b.name)) {
            let root = repo.worktree_root.as_deref().unwrap_or(cwd);
            let path = crate::git::canonicalize_with_parents(&root.join("..").join(format!(
                "{}.{}",
                repo.repo_name,
                crate::config::sanitize_branch_name(&name)
            )));
            ancestors(path.parent().ok_or_else(|| err("missing copy parent"))?)?;
            if metadata(&path)?.is_some()
                || !paths.insert(path.clone())
                || repo.list_worktrees()?.iter().any(|w| w.path == path)
            {
                return Err(err("copy worktree path already exists"));
            }
            Some(path)
        } else {
            None
        };
        copied.push(CopiedBranchEntry {
            source_branch: b.name.clone(),
            new_branch: name,
            oid: b.tip_oid.clone(),
            worktree_path: wt,
            place_id: None,
            slot: None,
            materialized_symlinks: vec![],
            copied_uncommitted: vec![],
        });
    }
    let mut frontiers = BTreeMap::new();
    if o.strategy == SubtreeStrategy::Accumulate {
        let plan = plan_accumulate_rewrite(&repo, &s, &o.to, o.dry_run)?;
        if !o.dry_run {
            frontiers = compute_rewritten_frontiers(&repo, &s, &plan)?;
        }
        for (b, e) in s.branches.iter().zip(&mut copied) {
            e.oid = plan
                .rewritten_tips
                .iter()
                .find(|t| t.full_ref == b.full_ref)
                .ok_or_else(|| err("incomplete subtree operation state"))?
                .new_tip_oid
                .clone();
        }
    }
    if o.dry_run {
        for e in &mut copied {
            if e.worktree_path.is_some()
                && let Some(src) = active.get(&e.source_branch)
            {
                e.materialized_symlinks =
                    materialize_parent_symlinks(src, None, &roots, true, fp, &mut vec![], |_| {
                        Ok(())
                    })?;
            }
        }
        return Ok(SubtreeCopyReport {
            dry_run: true,
            by: o.by,
            strategy: o.strategy,
            destination_branch: o.to.clone(),
            preview,
            copied,
            journal_op_id: None,
        });
    }
    let _lease = crate::ops_promote::journal::lease(c)?;
    pending(&repo)?;
    recheck(&repo, &s, &o.to, &destination_oid, &active)?;
    ensure_initialized(c)?;
    let before = store.read()?;
    if !semantic(&doc, &before) {
        return Err(err("family changed during copy preflight"));
    }
    let mut m = marker(before.clone(), SubtreeUndoRecoveryKind::Copy);
    for e in &copied {
        m.refs.push(PendingSubtreeRefRecord {
            branch: e.new_branch.clone(),
            before_oid: None,
            after_oid: e.oid.clone(),
            rollback_done: false,
        });
        if let Some(path) = &e.worktree_path {
            m.worktrees.push(PendingSubtreeWorktreeRecord {
                path: path.clone(),
                branch: e.new_branch.clone(),
                slot: None,
                owner_token: next_op_id(),
                dir_id: None,
                worktree_removed: false,
                rollback_done: false,
            });
        }
    }
    write_pending_subtree_op(c, &m)?;
    let result = (|| {
        let mut live_paths: Vec<_> = repo.list_worktrees()?.into_iter().map(|w| w.path).collect();
        for e in &mut copied {
            git(
                &repo,
                &["update-ref", &branch_ref(&e.new_branch), &e.oid, ""],
            )?;
            if let Some(path) = &e.worktree_path {
                let i = m
                    .worktrees
                    .iter()
                    .position(|w| &w.path == path)
                    .ok_or_else(|| err("incomplete subtree operation state"))?;
                let slot = crate::slots::SlotAllocator::new(c, &repo.repo_name, 100).allocate(
                    path,
                    &e.new_branch,
                    false,
                    &live_paths,
                )?;
                e.slot = Some(slot.slot);
                m.worktrees[i].slot = e.slot;
                write_pending_subtree_op(c, &m)?;
                let path_arg = path.to_string_lossy();
                let mut args = vec!["worktree", "add", &path_arg, &e.new_branch];
                if !o.run_hooks {
                    args.splice(0..0, ["-c", "core.hooksPath=/dev/null"]);
                }
                repo.git_checked(c, &args)?;
                live_paths.push(path.clone());
                let token = admin(&repo, path)?.join("vwt-subtree-owner.token");
                fs::write(&token, &m.worktrees[i].owner_token)
                    .map_err(|e| WtError::io(&token, e))?;
                m.worktrees[i].dir_id =
                    Some(vibe_reflink::dir_identity(path).map_err(|e| err(e.to_string()))?);
                write_pending_subtree_op(c, &m)?;
                stop(fp, F::AfterFirstCopyWorktree)?;
                if o.with_uncommitted
                    && let Some(src) = active.get(&e.source_branch)
                {
                    e.copied_uncommitted = copy_uncommitted_snapshot(&repo, src, path)?;
                }
                let mut ledger = m.symlinks.clone();
                e.materialized_symlinks = materialize_parent_symlinks(
                    path,
                    active.get(&e.source_branch).map(PathBuf::as_path),
                    &roots,
                    false,
                    fp,
                    &mut ledger,
                    |l| {
                        m.symlinks = l.to_vec();
                        write_pending_subtree_op(c, &m)
                    },
                )?;
            }
        }
        let mapping: BTreeMap<_, _> = s
            .branches
            .iter()
            .zip(&copied)
            .map(|(b, e)| (b.full_ref.clone(), branch_ref(&e.new_branch)))
            .collect();
        let mut after = before.clone();
        ensure_destination(&mut after, &dst, &destination_oid);
        let mut place_map = BTreeMap::new();
        for (b, e) in s.branches.iter().zip(&mut copied) {
            let parent = b
                .logical_parent
                .as_ref()
                .and_then(|p| mapping.get(p))
                .cloned()
                .unwrap_or(dst.clone());
            let parent_place = destination_place(&after, &parent);
            if let Some(path) = &e.worktree_path {
                let id = add_place(
                    &repo,
                    &mut after,
                    path,
                    &e.new_branch,
                    &e.oid,
                    parent_place.clone(),
                )?;
                e.place_id = Some(id.clone());
                if let Some(old) = &b.place_id {
                    place_map.insert(old.clone(), id);
                }
            }
            let mut record = before.branches[&b.full_ref].clone();
            record.full_ref = branch_ref(&e.new_branch);
            record.name = e.new_branch.clone();
            record.last_tip = Some(e.oid.clone());
            record.logical_parent = Some(parent.clone());
            record.merge_target = Some(
                b.merge_target
                    .as_ref()
                    .and_then(|r| mapping.get(r))
                    .cloned()
                    .unwrap_or(dst.clone()),
            );
            record.shelf_id = None;
            record.remote_cache = None;
            record.home = if let Some(id) = &e.place_id {
                BranchHome::Active {
                    place_id: id.clone(),
                }
            } else if let Some(id) = b
                .place_id
                .as_ref()
                .and_then(|id| place_map.get(id))
                .cloned()
                .or(parent_place)
            {
                BranchHome::Deferred { place_id: id }
            } else {
                BranchHome::Shelved
            };
            if let Some(f) = frontiers.get(&b.full_ref) {
                record.fork_frontier = f.clone();
                record.fork_confidence = ForkConfidence::Rewritten;
            }
            after.branches.insert(record.full_ref.clone(), record);
        }
        for (b, e) in s.branches.iter().zip(&copied) {
            if let Some(id) = &e.place_id {
                let old_parent = b
                    .place_id
                    .as_ref()
                    .and_then(|id| before.places.get(id))
                    .and_then(|p| p.parent_place.as_ref());
                let mapped = old_parent
                    .and_then(|id| place_map.get(id))
                    .cloned()
                    .or_else(|| destination_place(&after, &dst));
                after
                    .places
                    .get_mut(id)
                    .ok_or_else(|| err("missing copied place"))?
                    .parent_place = mapped;
            }
        }
        publish(&repo, &mut m, after, fp)?;
        let payload = SubtreeUndoPayload::Copy {
            target_branch: o.to.clone(),
            strategy: format!("{:?}", o.strategy),
            copied: copied
                .iter()
                .map(|e| SubtreeCopiedBranchUndo {
                    branch: e.new_branch.clone(),
                    created_oid: e.oid.clone(),
                    worktree_path: e.worktree_path.clone(),
                    place_id: e.place_id.clone(),
                    slot: e.slot,
                })
                .collect(),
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
    Ok(SubtreeCopyReport {
        dry_run: false,
        by: o.by,
        strategy: o.strategy,
        destination_branch: o.to.clone(),
        preview,
        copied,
        journal_op_id: Some(id),
    })
}

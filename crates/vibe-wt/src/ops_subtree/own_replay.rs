//! First-parent object replay with a durable queue of independent conflicts.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    accumulate::{branch_ref, git, live, owned_graph, precondition as err},
    frontier::*,
    own_session::*,
    *,
};
use crate::{
    RepoContext, WtEnv, WtError, WtResult,
    family::*,
    git::audit::without_preview_writes,
    git_client::*,
    ops_journal::{writers::*, *},
    shelf::ShelfStore,
};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Move with optional own-work catch-up.
/// ```
/// let _ = vibe_wt::ops_subtree::run_subtree_move_with_catch_up;
/// ```
pub fn run_subtree_move_with_catch_up(
    cwd: &Path,
    env: &WtEnv,
    o: &SubtreeCatchUpOptions,
) -> WtResult<SubtreeReplayOutcome> {
    if o.catch_up && o.base.strategy == SubtreeStrategy::Accumulate {
        return Err(WtError::InvalidInput {
            field: "catch-up".into(),
            reason: "catch-up conflicts with accumulate".into(),
        });
    }
    if !o.catch_up && o.base.strategy != SubtreeStrategy::Own {
        return run_subtree_move(cwd, env, &o.base).map(SubtreeReplayOutcome::Completed);
    }
    start(cwd, &o.base, None, o.catch_up)
}
/// Copy using own replay, retaining conflict recovery state.
/// ```
/// let _ = vibe_wt::ops_subtree::run_subtree_copy_own_outcome;
/// ```
pub fn run_subtree_copy_own_outcome(
    cwd: &Path,
    env: &WtEnv,
    o: &SubtreeCopyOptions,
) -> WtResult<SubtreeReplayOutcome> {
    if o.strategy != SubtreeStrategy::Own {
        return run_subtree_copy(cwd, env, o).map(SubtreeReplayOutcome::CopyCompleted);
    }
    start(
        cwd,
        &SubtreeMoveOptions {
            selector: o.selector.clone(),
            to: o.to.clone(),
            by: o.by,
            strategy: o.strategy,
            descendants_together: true,
            include_dependents: o.include_dependents,
            dry_run: o.dry_run,
        },
        Some(o),
        false,
    )
}
fn start(
    cwd: &Path,
    o: &SubtreeMoveOptions,
    copy: Option<&SubtreeCopyOptions>,
    catch_up: bool,
) -> WtResult<SubtreeReplayOutcome> {
    let (repo, mut session, active) = without_preview_writes(|| {
        let repo = RepoContext::discover(cwd)?;
        pending(&repo)?;
        let doc = FamilyStore::new(&repo.git_common_dir).read()?;
        let mut s =
            resolve_subtree_selection(&repo, &doc, &o.selector, o.by, &o.to, o.include_dependents)?;
        if !o.descendants_together {
            let root = if o.by == SubtreeBy::Branch {
                s.root_id.clone()
            } else {
                branch_ref(
                    doc.places[&s.root_id]
                        .attachment
                        .attached_branch()
                        .ok_or_else(|| err("root has no branch"))?,
                )
            };
            s.branches.retain(|b| b.full_ref == root);
            s.places.retain(|p| {
                p.attached_branch
                    .as_ref()
                    .is_some_and(|b| branch_ref(b) == root)
            });
        }
        let preview = build_subtree_preview(&repo, &doc, &s, &o.to, SubtreeStrategy::Own)?;
        let dst = live(&repo, &o.to)?;
        owned_graph(&repo, &s, &dst)?;
        let active = active(&repo)?;
        let mut branches = vec![];
        let mut names = BTreeSet::new();
        for b in &s.branches {
            let name = copy.map_or_else(
                || b.name.clone(),
                |o| o.name_template.replace("{name}", &b.name),
            );
            git(&repo, &["check-ref-format", "--branch", &name])?;
            if !names.insert(name.clone())
                || (copy.is_some()
                    && crate::ops_merge::resolve_ref_commit(&repo, &branch_ref(&name))?.is_some())
            {
                return Err(err("duplicate or existing copy branch"));
            }
            let path = if let Some(co) = copy {
                if co.all_living_branches || (co.create_worktrees && active.contains_key(&b.name)) {
                    let p = crate::git::canonicalize_with_parents(
                        &repo
                            .worktree_root
                            .as_deref()
                            .unwrap_or(cwd)
                            .join("..")
                            .join(format!(
                                "{}.{}",
                                repo.repo_name,
                                crate::config::sanitize_branch_name(&name)
                            )),
                    );
                    super::symlink::ancestors(
                        p.parent().ok_or_else(|| err("missing copy parent"))?,
                    )?;
                    if super::symlink::metadata(&p)?.is_some() {
                        return Err(err("copy worktree path exists"));
                    }
                    Some(p)
                } else {
                    None
                }
            } else {
                active.get(&b.name).cloned()
            };
            if copy.is_none() {
                if let Some(p) = &path {
                    crate::lease::ensure_unleased_strict_readonly(
                        &repo.git_common_dir,
                        p,
                        "own replay",
                    )?;
                }
            }
            let chain = git(&repo, &["rev-list", "--first-parent", &b.tip_oid])?;
            let mut commits: Vec<_> = chain
                .lines()
                .take_while(|oid| !b.fork_frontier.iter().any(|f| f == oid))
                .map(str::to_owned)
                .collect();
            commits.reverse();
            branches.push(OwnBranch {
                source: b.clone(),
                name,
                path,
                commits,
                cursor: 0,
                base: None,
                tip: None,
                done: false,
                shelf: None,
                captured: false,
                restored: false,
                restore_conflicted: false,
                dirty_fingerprint: None,
                before_fingerprint: None,
                backup_ref: None,
                published: false,
                mutated: false,
                copy_entry: None,
            });
        }
        let parent = destination_place(&doc, &branch_ref(&o.to));
        let moved_places = s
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
        let op_id = next_op_id();
        let session = SubtreeOwnSession {
            idempotency_key: format!("own:{op_id}"),
            op_id,
            backup_refs: vec![],
            phase: OwnPhase::Replaying,
            before_family: doc,
            selection: s,
            preview,
            destination: o.to.clone(),
            destination_oid: dst,
            branches,
            copy: copy.is_some(),
            catch_up,
            with_uncommitted: copy.is_some_and(|o| o.with_uncommitted),
            run_hooks: copy.is_some_and(|o| o.run_hooks),
            halted: None,
            conflict_ready: false,
            halted_worktree: PathBuf::new(),
            temp_worktree: false,
            queued_conflicts: vec![],
            aborted_worktrees_restored: BTreeSet::new(),
            removed_shelves: BTreeSet::new(),
            dropping_shelf: None,
            symlinks: vec![],
            moved_places,
            payload: None,
            journal_op_id: None,
            interrupt_at: None,
        };
        Ok((repo, session, active))
    })?;
    if o.dry_run {
        return Ok(session.outcome(true));
    }
    let c = &repo.git_common_dir;
    let _lease = crate::ops_promote::journal::lease(c)?;
    pending(&repo)?;
    recheck(
        &repo,
        &session.selection,
        &o.to,
        &session.destination_oid,
        &active,
    )?;
    let _guards = guards(&repo, &session)?;
    let _backups = InFlightBackupScope::enter(c)?;
    ensure_initialized(c)?;
    if !semantic(&FamilyStore::new(c).read()?, &session.before_family) {
        return Err(err("family drift"));
    }
    for b in &mut session.branches {
        let r =
            backup_refs::create_unified_backup_ref_at_common(c, &b.source.name, &b.source.tip_oid)?;
        b.backup_ref = Some(r.clone());
        session.backup_refs.push(r);
    }
    write_own_session(c, &session)?;
    capture(&repo, &mut session)?;
    advance(&repo, &mut session)?;
    finish_or_halt(&repo, &mut session)
}
fn capture(repo: &RepoContext, s: &mut SubtreeOwnSession) -> WtResult<()> {
    let c = &repo.git_common_dir;
    let active = active(repo)?;
    for i in 0..s.branches.len() {
        let b = s.branches[i].clone();
        if b.captured {
            continue;
        }
        if let Some(p) = active.get(&b.source.name) {
            if !s.copy || s.with_uncommitted {
                s.branches[i].before_fingerprint =
                    Some(crate::ops_undo::subtree_own::fingerprint(repo, p)?);
                s.branches[i].shelf = ShelfStore::new(c)
                    .shelve_worktree(repo, p, &b.source.name, b.source.place_id.as_deref(), false)?
                    .map(|m| m.shelf_id);
            }
        }
        s.branches[i].captured = true;
        write_own_session(c, s)?;
    }
    Ok(())
}
fn guards(
    repo: &RepoContext,
    s: &SubtreeOwnSession,
) -> WtResult<Vec<crate::lease::MutationLeaseGuard>> {
    s.branches
        .iter()
        .filter(|_| !s.copy)
        .filter_map(|b| b.path.as_ref())
        .map(|p| crate::lease::acquire_mutation_lease_guard(&repo.git_common_dir, p, "own replay"))
        .collect()
}
fn advance(repo: &RepoContext, s: &mut SubtreeOwnSession) -> WtResult<()> {
    for i in 0..s.branches.len() {
        if s.branches[i].done
            || s.halted == Some(i)
            || s.queued_conflicts.iter().any(|q| q.index == i)
        {
            continue;
        }
        let parent = s.branches[i]
            .source
            .logical_parent
            .as_ref()
            .and_then(|p| s.branches.iter().position(|b| &b.source.full_ref == p));
        if parent.is_some_and(|p| !s.branches[p].done) {
            continue;
        }
        if s.branches[i].base.is_none() {
            let base = parent
                .and_then(|p| s.branches[p].tip.clone())
                .unwrap_or_else(|| s.destination_oid.clone());
            s.branches[i].base = Some(base.clone());
            s.branches[i].tip = Some(base);
        }
        while s.branches[i].cursor < s.branches[i].commits.len() {
            let b = &s.branches[i];
            let commit = &b.commits[b.cursor];
            let base = b.tip.as_ref().ok_or_else(|| err("missing replay tip"))?;
            let ps = git(repo, &["show", "-s", "--format=%P", commit])?;
            let parent = match ps.split_whitespace().next() {
                Some(p) => p.to_owned(),
                None => {
                    let empty = git(repo, &["mktree"])?;
                    git(repo, &["commit-tree", &empty, "-m", "Empty replay base"])?
                }
            };
            let tree = {
                let out = repo.git(
                    &repo.git_common_dir,
                    &[
                        "merge-tree",
                        "--write-tree",
                        &format!("--merge-base={parent}"),
                        base,
                        commit,
                    ],
                )?;
                if out.status_code == Some(1) {
                    if s.halted.is_none() {
                        materialize(repo, s, i)?;
                    } else {
                        s.queued_conflicts.push(QueuedConflictBranch { index: i });
                    }
                    write_own_session(&repo.git_common_dir, s)?;
                    break;
                }
                if !out.success {
                    return Err(err(String::from_utf8_lossy(&out.stderr)));
                }
                out.stdout_trimmed()
                    .lines()
                    .next()
                    .ok_or_else(|| err("merge-tree omitted tree"))?
                    .to_owned()
            };
            let message = git(repo, &["show", "-s", "--format=%B", commit])?;
            let author = git(repo, &["show", "-s", "--format=%an%x1f%ae%x1f%aI", commit])?;
            let parts: Vec<_> = author.split('\u{1f}').collect();
            let [author_name, author_email, author_date] = parts.as_slice() else {
                return Err(err("missing source commit author metadata"));
            };
            let out = crate::git::run_git(
                &repo.repo_root,
                &[
                    "-c",
                    "commit.gpgSign=false",
                    "commit-tree",
                    &tree,
                    "-p",
                    base,
                    "-m",
                    &message,
                ],
                &[
                    ("GIT_AUTHOR_NAME", OsStr::new(author_name)),
                    ("GIT_AUTHOR_EMAIL", OsStr::new(author_email)),
                    ("GIT_AUTHOR_DATE", OsStr::new(author_date)),
                ],
                None,
            )?;
            if !out.success {
                return Err(err(String::from_utf8_lossy(&out.stderr)));
            }
            let tip = out.stdout_trimmed();
            s.branches[i].tip = Some(tip);
            s.branches[i].cursor += 1;
            write_own_session(&repo.git_common_dir, s)?;
        }
        if s.branches[i].cursor == s.branches[i].commits.len() {
            s.branches[i].done = true;
            write_own_session(&repo.git_common_dir, s)?;
        }
    }
    Ok(())
}
fn materialize(repo: &RepoContext, s: &mut SubtreeOwnSession, i: usize) -> WtResult<()> {
    s.prepare_checkout(repo, i)?;
    let b = s.branches[i].clone();
    let base = b.tip.as_ref().ok_or_else(|| err("missing conflict base"))?;
    s.halted = Some(i);
    s.conflict_ready = false;
    s.temp_worktree = s.copy || b.path.is_none();
    s.halted_worktree = if s.temp_worktree {
        repo.git_common_dir
            .join(format!("vwt/tmp/own-conflict-{}-{i}", s.op_id))
    } else {
        b.path
            .clone()
            .ok_or_else(|| err("missing conflict checkout"))?
    };
    write_own_session(&repo.git_common_dir, s)?;
    let p = &s.halted_worktree;
    if s.temp_worktree {
        repo.git_checked(
            &repo.git_common_dir,
            &[
                "-c",
                "core.hooksPath=/dev/null",
                "worktree",
                "add",
                "--detach",
                &p.to_string_lossy(),
                base,
            ],
        )?;
    } else {
        crate::ops_undo::subtree_own::clear_checkout(repo, p, &b.source.tip_oid)?;
        repo.git_checked(
            p,
            &[
                "-c",
                "core.hooksPath=/dev/null",
                "checkout",
                "--detach",
                base,
            ],
        )?;
    }
    let commit = &b.commits[b.cursor];
    let ps = git(repo, &["show", "-s", "--format=%P", commit])?;
    let mut args = vec!["-c", "commit.gpgSign=false", "cherry-pick"];
    if ps.split_whitespace().count() > 1 {
        args.extend(["-m", "1"]);
    }
    args.push(commit);
    let out = repo.git(p, &args)?;
    if out.success || ConflictSet::inspect(repo, p)?.in_progress != Some(ConflictOpKind::CherryPick)
    {
        return Err(err("expected materialized cherry-pick conflict"));
    }
    s.conflict_ready = true;
    write_own_session(&repo.git_common_dir, s)
}
fn finish_or_halt(repo: &RepoContext, s: &mut SubtreeOwnSession) -> WtResult<SubtreeReplayOutcome> {
    if let Some(i) = s.halted {
        let mut skipped = BTreeSet::from([s.branches[i].source.full_ref.clone()]);
        for b in &s.branches {
            if b.source
                .logical_parent
                .as_ref()
                .is_some_and(|p| skipped.contains(p))
            {
                skipped.insert(b.source.full_ref.clone());
            }
        }
        return Ok(SubtreeReplayOutcome::HaltedOnConflict(
            SubtreeOwnConflictReport {
                session_id: s.op_id.clone(),
                halted_branch: s.branches[i].source.name.clone(),
                halted_worktree: s.halted_worktree.clone(),
                skipped_descendants: s
                    .branches
                    .iter()
                    .filter(|b| {
                        skipped.contains(&b.source.full_ref)
                            && b.source.full_ref != s.branches[i].source.full_ref
                    })
                    .map(|b| b.source.name.clone())
                    .collect(),
                completed_branches: s
                    .branches
                    .iter()
                    .filter(|b| b.done)
                    .map(|b| b.name.clone())
                    .collect(),
                conflicts: ConflictSet::inspect(repo, &s.halted_worktree)?.entries,
            },
        ));
    }
    s.finalize(repo)
}
/// Continue the active conflict or finish already committed cleanup.
/// ```
/// let _ = vibe_wt::ops_subtree::continue_subtree_own;
/// ```
pub fn continue_subtree_own(cwd: &Path, _env: &WtEnv) -> WtResult<SubtreeReplayOutcome> {
    let repo = RepoContext::discover(cwd)?;
    let c = &repo.git_common_dir;
    let _lease = crate::ops_promote::journal::lease(c)?;
    let mut s = read_own_session(c)?.ok_or_else(|| err("no own replay session"))?;
    match probe_subtree_journal_durable(c, &s.idempotency_key) {
        JournalDurableState::Unknown(why) => return Err(err(why)),
        JournalDurableState::Durable(id) => {
            s.journal_op_id = Some(id);
            s.phase = OwnPhase::CommittedCleanup;
            s.cleanup(&repo)?;
            return Ok(s.outcome(false));
        }
        JournalDurableState::NotPublished => (),
    }
    if s.phase == OwnPhase::CommittedCleanup {
        return Err(err("committed journal missing; refusing replay"));
    }
    if matches!(s.phase, OwnPhase::Aborting | OwnPhase::AbortedCleanup) {
        return Err(err("rollback in progress; run --abort"));
    }
    let _guards = guards(&repo, &s)?;
    capture(&repo, &mut s)?;
    if let Some(i) = s.halted {
        let set = ConflictSet::inspect(&repo, &s.halted_worktree)?;
        if !s.conflict_ready && set.in_progress.is_none() {
            return Err(err("conflict setup incomplete; run --abort"));
        }
        if set.entries.iter().any(|e| e.has_markers) {
            return Err(err("conflict markers remain"));
        }
        if set.in_progress.is_some() {
            crate::git_client::continue_in_progress_op_with_held_lease(&s.halted_worktree)?;
        }
        s.branches[i].tip = Some(repo.git_checked(&s.halted_worktree, &["rev-parse", "HEAD"])?);
        s.branches[i].cursor += 1;
        s.halted = None;
        write_own_session(c, &s)?;
    }
    s.remove_temp(&repo)?;
    write_own_session(c, &s)?;
    advance(&repo, &mut s)?;
    if s.halted.is_none() && !s.queued_conflicts.is_empty() {
        let q = s.queued_conflicts.remove(0);
        materialize(&repo, &mut s, q.index)?;
    }
    finish_or_halt(&repo, &mut s)
}
/// Abort unpublished replay while retaining committed work.
/// ```
/// let _ = vibe_wt::ops_subtree::abort_subtree_own;
/// ```
pub fn abort_subtree_own(cwd: &Path, _env: &WtEnv) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let c = &repo.git_common_dir;
    let _lease = crate::ops_promote::journal::lease(c)?;
    let mut s = read_own_session(c)?.ok_or_else(|| err("no own replay session"))?;
    match probe_subtree_journal_durable(c, &s.idempotency_key) {
        JournalDurableState::Unknown(why) => return Err(err(why)),
        JournalDurableState::Durable(_) => {
            return Err(err(
                "already committed; run --continue for cleanup, then vwt undo",
            ));
        }
        JournalDurableState::NotPublished => (),
    }
    if s.phase == OwnPhase::CommittedCleanup {
        return Err(err("already committed; use vwt undo"));
    }
    if s.phase == OwnPhase::AbortedCleanup {
        return s.cleanup(&repo);
    }
    let _guards = guards(&repo, &s)?;
    s.rollback(&repo)
}

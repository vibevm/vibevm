//! Write-ahead phase boundaries and publication under the common-dir lock.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{
    git_client::{ConflictOpKind, ConflictSet},
    ops_journal::*,
    ops_promote::journal as disk,
    ops_undo::subtree_own::fingerprint,
    shelf::ShelfStore,
};
use RebasePhase::*;
use std::fs;

fn capture_rebase(r: &RepoContext, s: &InteractiveRebaseState) {
    crate::local_history::hooks::before_worktree_mutation(
        &r.git_common_dir,
        &s.worktree_path,
        &crate::WtEnv::from_process(),
        Some(&s.op_id),
        crate::local_history::HistoryReason::BeforeRebase,
        Some("rebase"),
    );
}
fn file(c: &Path) -> PathBuf {
    c.join("vwt/interactive-rebase-session.json")
}
#[derive(Serialize, Deserialize)]
pub(super) struct Session {
    #[serde(flatten)]
    pub(super) state: InteractiveRebaseState,
    #[serde(default)]
    pub(super) checkout: Option<String>,
    #[serde(default)]
    capture_hash: Option<String>,
}
pub(super) fn load(c: &Path) -> WtResult<Option<Session>> {
    disk::load(&file(c))
}
pub(super) fn live<T>(
    path: &Path,
    f: impl FnOnce(&RepoContext, &Path, Option<Session>) -> WtResult<T>,
) -> WtResult<T> {
    let repo = without_preview_writes(|| RepoContext::discover(path))?;
    let c = &repo.git_common_dir;
    let p = root(&repo)?;
    disk::dir(&c.join("vwt"))?;
    let _lock = disk::lock(&c.join("vwt/interactive-rebase.lock"))?;
    let _lease = crate::lease::acquire_mutation_lease_guard(c, p, "interactive rebase")?;
    let _backup = writers::InFlightBackupScope::enter(c)?;
    let session = load(c)?;
    if let Some(x) = &session {
        let s = &x.state;
        require(
            s.schema == 1
                && s.worktree_path == p
                && s.next_index <= s.steps.len()
                && !s.steps.is_empty(),
            "invalid session or wrong worktree",
        )?;
        require(oid(p, &s.backup_ref)? == s.before_oid, "backup moved")?;
        let tip = oid(p, &local_branch_ref(&s.branch))?;
        require(
            tip == s.before_oid
                || (matches!(s.phase, Finalizing | RestoringShelf) && tip == s.current_oid),
            "branch moved",
        )?;
    }
    f(&repo, p, session)
}
pub(super) fn root(repo: &RepoContext) -> WtResult<&Path> {
    repo.worktree_root
        .as_deref()
        .ok_or_else(|| bad("worktree required"))
}
pub(super) fn idle(repo: &RepoContext, p: &Path) -> WtResult<()> {
    let set = ConflictSet::inspect(repo, p)?;
    require(
        set.in_progress.is_none()
            && set.other_in_progress_op.is_none()
            && set.entries.is_empty()
            && crate::ops_journal::read_pending_pull_op_gc_guard_readonly(&repo.git_common_dir)?
                .is_none(),
        "foreign Git operation, pending pull, or unmerged paths",
    )
}
pub(super) fn clean(p: &Path) -> WtResult<()> {
    require(
        git(p, &["status", "--porcelain", "-uno"])?.is_empty(),
        "unexpected tracked or staged changes",
    )
}
impl Session {
    pub(super) fn begin(repo: &RepoContext, mut s: InteractiveRebaseState) -> WtResult<Self> {
        let p = &s.worktree_path;
        let c = &repo.git_common_dir;
        s.backup_ref =
            backup_refs::create_unified_backup_ref_at_common(c, &s.branch, &s.before_oid)?;
        require(oid(p, &s.backup_ref)? == s.before_oid, "invalid backup")?;
        capture_rebase(repo, &s);
        let hash = fingerprint(repo, p)?;
        if let Some(m) = ShelfStore::new(c).shelve_worktree(repo, p, &s.branch, None, false)? {
            s.shelf_id = Some(m.shelf_id);
            s.captured_untracked = m.untracked_entries.into_iter().map(|e| e.path).collect();
        }
        let x = Self {
            checkout: Some(s.before_oid.clone()),
            state: s,
            capture_hash: Some(hash),
        };
        x.save(repo)?;
        Ok(x)
    }
    pub(super) fn save(&self, r: &RepoContext) -> WtResult<()> {
        disk::json(&file(&r.git_common_dir), self)
    }
    pub(super) fn phase(&mut self, r: &RepoContext, phase: RebasePhase) -> WtResult<()> {
        self.state.phase = phase;
        self.save(r)
    }
    pub(super) fn prepare(&mut self, r: &RepoContext) -> WtResult<()> {
        let s = &self.state;
        let p = &s.worktree_path;
        idle(r, p)?;
        attached(s, &s.before_oid)?;
        if let Some(id) = &s.shelf_id {
            let m = ShelfStore::new(&r.git_common_dir).read_manifest(id)?;
            require(
                m.base_oid == s.before_oid
                    && m.untracked_entries
                        .iter()
                        .map(|e| &e.path)
                        .eq(&s.captured_untracked),
                "shelf drift",
            )?;
            let original = self.capture_hash.as_ref() == Some(&fingerprint(r, p)?);
            if original {
                require(
                    git(p, &["status", "--porcelain", "--", ".env.vwt"])?.is_empty(),
                    "uncaptured environment changes",
                )?;
                unobstructed(p, &s.before_oid)?;
                capture_rebase(r, s);
                git(p, &["reset", "--hard", &s.before_oid])?;
            } else {
                clean(p)?;
            }
            for e in m.untracked_entries {
                let path = p.join(&e.path);
                if !path.try_exists().map_err(|e| WtError::io(&path, e))? && !path.is_symlink() {
                    continue;
                }
                verify_untracked(p, &e)?;
                fs::remove_file(&path).map_err(|e| WtError::io(&path, e))?;
            }
        }
        clean(p)?;
        self.phase(r, Running)
    }
    pub(super) fn detach(&mut self, r: &RepoContext) -> WtResult<()> {
        let s = &self.state;
        let p = &s.worktree_path;
        idle(r, p)?;
        clean(p)?;
        let h = oid(p, "HEAD")?;
        let b = branch(p)?;
        require(
            (b.as_deref() == Some(&s.branch) && h == s.before_oid)
                || (b.is_none() && (h == s.current_oid || Some(&h) == self.checkout.as_ref())),
            "unexpected checkout",
        )?;
        capture_rebase(r, s);
        unobstructed(p, &s.current_oid)?;
        git(
            p,
            &[
                "checkout",
                "--no-overwrite-ignore",
                "--detach",
                &s.current_oid,
            ],
        )?;
        self.checkout = Some(s.current_oid.clone());
        Ok(())
    }
    fn restore(&mut self, r: &RepoContext, abort: bool) -> WtResult<()> {
        let s = &self.state;
        let Some(id) = &s.shelf_id else { return Ok(()) };
        if s.shelf_restored {
            return Ok(());
        }
        let p = s.worktree_path.clone();
        let id = id.clone();
        let store = ShelfStore::new(&r.git_common_dir);
        if abort && s.phase == AbortRestoringShelf && !present(&store, &id)? {
            return Ok(());
        }
        clean(&p)?;
        require(
            git(&p, &["ls-files", "--others", "--exclude-standard", "-z"])?.is_empty(),
            "ambiguous untracked changes",
        )?;
        self.phase(
            r,
            if abort {
                AbortRestoringShelf
            } else {
                RestoringShelf
            },
        )?;
        require(
            store.unshelve_to_worktree(r, &p, &id, false)?.is_applied(),
            "shelf restore conflicted",
        )?;
        self.state.shelf_restored = true;
        self.save(r)
    }
    fn clear(&self, r: &RepoContext) -> WtResult<()> {
        let c = &r.git_common_dir;
        let store = ShelfStore::new(c);
        if let Some(id) = &self.state.shelf_id
            && present(&store, id)?
        {
            store.drop_shelf(r, id)?;
        }
        let path = file(c);
        fs::remove_file(&path).map_err(|e| WtError::io(&path, e))?;
        disk::sync_dir(&c.join("vwt"))
    }
    pub(super) fn finish(&mut self, r: &RepoContext) -> WtResult<RebaseOutcome> {
        let s = &self.state;
        let c = &r.git_common_dir;
        let p = &s.worktree_path;
        idle(r, p)?;
        let full = local_branch_ref(&s.branch);
        if s.phase == Finalizing && !s.shelf_restored {
            let tip = oid(p, &full)?;
            if tip == s.before_oid {
                require(oid(p, &s.backup_ref)? == s.before_oid, "backup moved")?;
                admit(
                    &inspect_branch_rewrite_safety(
                        r,
                        p,
                        Some(&s.branch),
                        Some(&s.before_oid),
                        &s.onto_oid,
                        Some(&s.affected_oids),
                        true,
                    )?,
                    s.allow_pushed,
                )?;
                self.detach(r)?;
                git(
                    &self.state.worktree_path,
                    &[
                        "update-ref",
                        &full,
                        &self.state.current_oid,
                        &self.state.before_oid,
                    ],
                )?;
            } else {
                require(tip == s.current_oid, "branch moved")?;
            }
            self.attach(r, false)?;
        }
        let s = &self.state;
        attached(s, &s.current_oid)?;
        let logged = journal(c, s)?;
        if !logged {
            self.restore(r, false)?;
            let s = &mut self.state;
            FamilyStore::new(c).change(|d| {
                for place in d
                    .places
                    .values_mut()
                    .filter(|x| Path::new(&x.path) == s.worktree_path)
                {
                    place.head_cursor = Some(HeadCursor {
                        head_oid: Some(s.current_oid.clone()),
                        attached_branch: Some(s.branch.clone()),
                        reflog_tip_entry: None,
                    });
                }
                if let Some(b) = d.branches.get_mut(&full) {
                    b.last_tip = Some(s.current_oid.clone());
                }
                Ok(())
            })?;
            s.child_branches = mark_child_branches_needs_alignment(c, &full, &s.affected_oids)?;
            self.save(r)?;
            record(c, &self.state)?;
        }
        self.clear(r)?;
        let s = &self.state;
        let reword = s.steps.iter().find(|x| x.action == RebaseAction::Reword);
        let output_commits = s
            .steps
            .iter()
            .filter(|x| {
                matches!(
                    x.action,
                    RebaseAction::Pick | RebaseAction::Reword | RebaseAction::Edit
                )
            })
            .count();
        Ok(RebaseOutcome::Completed {
            branch: s.branch.clone(),
            pushed_refs: s.pushed_refs.clone(),
            input_commits: s.steps.len(),
            output_commits,
            dropped_commits: s
                .steps
                .iter()
                .filter(|x| x.action == RebaseAction::Drop)
                .count(),
            reword_source_oid: reword.map(|x| x.oid.clone()),
            reword_subject: reword.and_then(|x| {
                x.new_message
                    .as_deref()?
                    .trim()
                    .lines()
                    .next()
                    .map(str::to_owned)
            }),
            op_id: s.op_id.clone(),
            before_oid: s.before_oid.clone(),
            after_oid: s.current_oid.clone(),
            backup_ref: s.backup_ref.clone(),
            aligned_children: s.child_branches.clone(),
        })
    }
    fn attach(&self, r: &RepoContext, abort: bool) -> WtResult<()> {
        let s = &self.state;
        let p = &s.worktree_path;
        idle(r, p)?;
        clean(p)?;
        let target = if abort { &s.before_oid } else { &s.current_oid };
        let h = oid(p, "HEAD")?;
        capture_rebase(r, s);
        if branch(p)?.is_none() {
            require(
                h == *target || Some(&h) == self.checkout.as_ref() || h == s.current_oid,
                "unexpected detached HEAD",
            )?;
            unobstructed(p, target)?;
            git(p, &["checkout", "--no-overwrite-ignore", &s.branch])?;
        }
        attached(s, target)?;
        clean(p)?;
        unobstructed(p, target)?;
        git(p, &["reset", "--hard", target])?;
        Ok(())
    }
    pub(super) fn abort(&mut self, r: &RepoContext) -> WtResult<()> {
        let s = &self.state;
        let p = &s.worktree_path;
        require(
            !matches!(s.phase, Finalizing | RestoringShelf),
            "rebase is already finalizing; run continue/recover to complete",
        )?;
        require(
            oid(p, &local_branch_ref(&s.branch))? == s.before_oid,
            "branch moved",
        )?;
        let set = ConflictSet::inspect(r, p)?;
        if set.in_progress == Some(ConflictOpKind::CherryPick) {
            require(
                matches!(
                    s.phase,
                    MaterializingConflict | HaltedConflict | ResolvingConflict | Aborting
                ),
                "foreign cherry-pick",
            )?;
            let owned = owned(r, s)?;
            require(
                s.conflicted_paths.is_empty()
                    || owned
                        .entries
                        .iter()
                        .all(|e| s.conflicted_paths.contains(&e.rel_path)),
                "unrelated unmerged entries",
            )?;
            unobstructed(p, &s.current_oid)?;
            capture_rebase(r, s);
            self.phase(r, Aborting)?;
            git(&self.state.worktree_path, &["cherry-pick", "--abort"])?;
        } else {
            idle(r, p)?;
        }
        if self.state.phase == Preparing {
            self.prepare(r)?;
        }
        if self.state.phase != AbortRestoringShelf {
            self.phase(r, Aborting)?;
            self.attach(r, true)?;
        }
        attached(&self.state, &self.state.before_oid)?;
        self.restore(r, true)?;
        self.clear(r)
    }
}
fn attached(s: &InteractiveRebaseState, target: &str) -> WtResult<()> {
    let p = &s.worktree_path;
    require(
        branch(p)?.as_ref() == Some(&s.branch) && oid(p, "HEAD")? == target,
        "unexpected branch or tip",
    )
}
fn present(store: &ShelfStore, id: &str) -> WtResult<bool> {
    Ok(store.list_shelves()?.iter().any(|m| m.shelf_id == id))
}
fn journal(c: &Path, s: &InteractiveRebaseState) -> WtResult<bool> {
    for e in list_entries(c)? {
        if e.op_id == s.op_id {
            require(
                e.verb == JournalVerb::Rebase
                    && e.branch.as_ref() == Some(&s.branch)
                    && e.before_oid.as_ref() == Some(&s.before_oid)
                    && e.after_oid.as_ref() == Some(&s.current_oid)
                    && e.backup_refs == [s.backup_ref.as_str()],
                "journal collision",
            )?;
            return Ok(true);
        }
    }
    Ok(false)
}
fn record(c: &Path, s: &InteractiveRebaseState) -> WtResult<()> {
    let summary = s.summary.clone().unwrap_or_else(|| {
        format!(
            "interactive rebase of {} (back to {})",
            s.branch,
            &s.before_oid[..7]
        )
    });
    let mut e = JournalEntry::new(JournalVerb::Rebase, true, summary);
    e.op_id = s.op_id.clone();
    e.branch = Some(s.branch.clone());
    e.worktree_path = Some(s.worktree_path.clone());
    e.before_oid = Some(s.before_oid.clone());
    e.after_oid = Some(s.current_oid.clone());
    e.backup_refs.push(s.backup_ref.clone());
    append_entry(c, &e)?;
    require(journal(c, s)?, "journal not durable")
}
pub(super) fn check_markers(r: &RepoContext, s: &InteractiveRebaseState) -> WtResult<()> {
    for path in &s.conflicted_paths {
        let p = &s.worktree_path;
        let out = r.git(p, &["show", &format!(":{path}")])?;
        if !out.success {
            require(
                git(p, &["--literal-pathspecs", "ls-files", "-z", "--", path])?.is_empty(),
                "cannot read staged file",
            )?;
            continue;
        }
        for line in out.stdout.split(|b| *b == b'\n') {
            require(
                ![b"<<<<<<<", b"=======", b">>>>>>>"]
                    .iter()
                    .any(|m| line.starts_with(*m)),
                "staged conflict markers",
            )?;
        }
    }
    Ok(())
}
pub(super) fn active(x: Option<Session>) -> WtResult<Session> {
    x.ok_or_else(|| bad("no active interactive rebase"))
}

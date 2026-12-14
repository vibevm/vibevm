//! Journal-backed creation rooted at the calling checkout.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use crate::{
    family::{self, FamilyNode, FamilyStore, PendingOp, PendingPhase, TransferMode, transfer},
    hydrate::ProtectionManifest,
};
use std::collections::BTreeSet;

fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "child".into(),
        reason: reason.into(),
    }
}
pub(super) struct Parent {
    pub(super) path: PathBuf,
    pub(super) branch: String,
    pub(super) oid: String,
}
pub(super) fn validate(repo: &RepoContext, opts: &SwitchOptions) -> WtResult<Option<Parent>> {
    if !opts.child {
        return if opts.no_stash {
            Err(invalid("--no-stash requires --child"))
        } else {
            Ok(None)
        };
    }
    if opts.base.is_some() {
        return Err(invalid("--base conflicts with --child"));
    }
    if matches!(opts.target.as_str(), "@" | "^" | "-")
        || opts.target.contains("{{")
        || opts.target.contains("{%")
        || !crate::is_valid_literal_branch_name(&opts.target)
        || branch_exists(repo, &opts.target)?
    {
        return Err(invalid("a fresh literal branch name is required"));
    }
    validate_branch_name(&opts.target)?;
    transfer::git(
        &repo.git_common_dir,
        None,
        &["check-ref-format", "--branch", &opts.target],
    )?;
    let path = repo
        .worktree_root
        .as_ref()
        .ok_or_else(|| invalid("child creation requires a checked-out parent"))?;
    let branch = repo
        .git_checked(path, &["symbolic-ref", "--short", "HEAD"])
        .map_err(|_| invalid("parent is detached"))?;
    let oid = transfer::head(path).map_err(|_| invalid("parent must have a committed HEAD"))?;
    Ok(Some(Parent {
        path: path.clone(),
        branch,
        oid,
    }))
}
/// Publish the verified checkout only after host initialization succeeds.
/// ```
/// let _publish = vibe_wt::finalize_pending_child;
/// ```
pub fn finalize_pending_child(
    repo: &RepoContext,
    op_id: &str,
    mode: TransferMode,
) -> WtResult<FamilyNode> {
    family::commit_create(&FamilyStore::new(&repo.git_common_dir), op_id, mode)
}
/// Keep a failed host initialization inspectable, without publishing a family edge.
/// ```
/// let _retain = vibe_wt::mark_pending_child_partial;
/// ```
pub fn mark_pending_child_partial(repo: &RepoContext, op_id: &str) -> WtResult<()> {
    family::mark_partial(&FamilyStore::new(&repo.git_common_dir), op_id)
}

pub(super) struct Child {
    op: PendingOp,
    parent: Parent,
    mode: TransferMode,
    copied_dirty: BTreeSet<PathBuf>,
    pub paths: ProtectionManifest,
}
impl Child {
    pub(super) fn copied_dirty_paths(&self) -> Option<&BTreeSet<PathBuf>> {
        (self.mode == TransferMode::DirtyCopy).then_some(&self.copied_dirty)
    }
    pub(super) fn finish(
        self,
        repo: &RepoContext,
        defer: bool,
        report: &mut SwitchReport,
    ) -> WtResult<()> {
        if !defer && let Err(e) = finalize_pending_child(repo, &self.op.op_id, self.mode) {
            mark_pending_child_partial(repo, &self.op.op_id)?;
            return Err(e);
        }
        report.pending_op_id = defer.then_some(self.op.op_id);
        report.family_id = Some(self.op.node_id);
        report.parent_family_id = self.op.parent_id;
        report.parent_branch = Some(self.parent.branch);
        report.parent_oid = Some(self.parent.oid);
        report.transfer_mode = Some(self.mode);
        report.protected_paths = self.paths;
        Ok(())
    }
    pub(super) fn id(&self) -> &str {
        &self.op.op_id
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn create(
    repo: &RepoContext,
    cwd: &Path,
    cfg: &ResolvedConfig,
    worktrees: &[WorktreeInfo],
    opts: &SwitchOptions,
    parent: Parent,
    before_verify: &dyn Fn(),
) -> WtResult<(SwitchResolution, Child)> {
    let dest = compute_destination_path(repo, cwd, cfg, &opts.target, opts)?;
    crate::ops_switch::history::validate_candidate_worktree_path_for_branch(
        repo,
        worktrees,
        &dest,
        Some(&opts.target),
    )?;
    let dest_str = dest
        .to_str()
        .ok_or_else(|| invalid("non-UTF-8 worktree path"))?;
    let mut paths = transfer::base_manifest(&parent.path, &parent.oid)?;
    let snapshot = (!opts.no_stash)
        .then(|| transfer::Snapshot::capture(&parent.path, &parent.oid))
        .transpose()?;
    let store = FamilyStore::new(&repo.git_common_dir);
    let doc = family::reconcile(&store)?;
    let parent_id = doc
        .nodes
        .values()
        .find(|n| Path::new(&n.path) == parent.path && n.branch.as_ref() == Some(&parent.branch))
        .ok_or_else(|| invalid("parent is not a live attached family node"))?;
    let op = family::reserve_create(&store, &parent_id.id, &opts.target, &dest, &parent.oid)?;
    let mut copied_dirty = BTreeSet::new();
    let result = (|| {
        let backup = if fs::symlink_metadata(&dest).is_ok() {
            if !opts.clobber {
                return Err(WtError::PathOverlap {
                    candidate: dest.clone(),
                    existing: dest.clone(),
                });
            }
            Some(atomic_clobber_backup(&dest)?)
        } else {
            None
        };
        let mut args = vec!["worktree", "add"];
        if snapshot.is_some() {
            args.push("--no-checkout");
        }
        args.extend(["-b", &opts.target, "--", dest_str, &parent.oid]);
        transfer::git(&parent.path, None, &args)?;
        family::mark_phase(&store, &op.op_id, PendingPhase::Added)?;
        if let Some(s) = &snapshot {
            family::mark_phase(&store, &op.op_id, PendingPhase::Transferring)?;
            copied_dirty = s.install(&parent.path, &dest, &mut paths)?;
        }
        before_verify();
        if transfer::head(&dest)? != parent.oid {
            return Err(invalid("child HEAD differs from pinned base"));
        }
        if transfer::head(&parent.path).ok().as_ref() != Some(&parent.oid)
            || repo
                .git_checked(&parent.path, &["symbolic-ref", "--short", "HEAD"])
                .ok()
                .as_ref()
                != Some(&parent.branch)
        {
            return Err(invalid("source_changed: parent HEAD changed"));
        }
        if let Some(s) = &snapshot {
            s.verify()?;
        }
        Ok(SwitchResolution {
            target_path: dest.clone(),
            branch: Some(opts.target.clone()),
            created: true,
            branch_created: true,
            clobbered_backup: backup,
        })
    })();
    match result {
        Ok(res) => Ok((
            res,
            Child {
                op,
                parent,
                mode: if opts.no_stash {
                    TransferMode::CommitsOnly
                } else {
                    TransferMode::DirtyCopy
                },
                paths,
                copied_dirty,
            },
        )),
        Err(e) => {
            if family::cancel_pending(&store, &op.op_id).is_err() {
                family::mark_partial(&store, &op.op_id)?;
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::SyncSourceMtime::Enabled, hydrate::sync_donor_source_mtimes};
    use std::time::{Duration, UNIX_EPOCH};
    #[test]
    fn copied_dirty_adapter_excludes_uncopied_protected_paths_in_both_modes() {
        let time = |secs| UNIX_EPOCH + Duration::from_secs(secs);
        let modified = |p: &Path| fs::metadata(p).unwrap().modified().unwrap();
        let lib = Path::new("src/lib.rs");
        let dirty = Path::new("src/dirty.rs");
        let deleted = Path::new("src/unstaged_deleted.rs");
        for no_stash in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("main");
            fs::create_dir_all(root.join("src")).unwrap();
            let git = |args: &[&str]| transfer::git(&root, None, args).unwrap();
            git(&["init", "-b", "main"]);
            for p in [lib, dirty, deleted] {
                fs::write(root.join(p), "base\n").unwrap();
            }
            git(&["add", "."]);
            git(&["config", "user.name", "Tester"]);
            git(&["config", "user.email", "t@example.org"]);
            git(&["commit", "-m", "base"]);
            let repo = RepoContext::discover(&root).unwrap();
            family::ensure_initialized(&repo.git_common_dir).unwrap();
            let backdate = |p: &Path, t| {
                fs::File::open(root.join(p))
                    .unwrap()
                    .set_modified(time(t))
                    .unwrap()
            };
            fs::write(root.join(dirty), "changed\n").unwrap();
            backdate(dirty, 1_700_001_000);
            fs::remove_file(root.join(deleted)).unwrap();
            let opts = SwitchOptions {
                target: "topic".into(),
                child: true,
                no_stash,
                ..Default::default()
            };
            let parent = validate(&repo, &opts).unwrap().unwrap();
            let cfg = ResolvedConfig::defaults_for(false);
            let trees = repo.list_worktrees().unwrap();
            let (res, state) = create(&repo, &root, &cfg, &trees, &opts, parent, &|| {}).unwrap();
            for p in [lib, dirty, deleted] {
                assert!(state.paths.contains(p));
            }
            let copied = state.copied_dirty_paths();
            let expected = BTreeSet::from([dirty.to_owned()]);
            assert_eq!(copied, (!no_stash).then_some(&expected));
            let dst = res.target_path;
            let path = dst.join(lib);
            for p in [root.join(lib), path.clone()] {
                fs::write(p, "post-install mutation\n").unwrap();
            }
            backdate(lib, 1_700_003_000);
            let saved = modified(&path);
            let sync =
                |set| sync_donor_source_mtimes(&repo, &root, &dst, Enabled, true, set).unwrap();
            sync(copied);
            if !no_stash {
                assert_eq!(modified(&dst.join(dirty)), time(1_700_001_000));
            }
            assert!(saved > time(1_700_003_000));
            assert_eq!(modified(&path), saved);
            // Negative control for both DirtyCopy and CommitsOnly.
            sync(Some(&state.paths));
            assert_eq!(modified(&path), time(1_700_003_000));
        }
    }
}

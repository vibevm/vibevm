#![deny(unsafe_code)]
//! Host workspace cleanup, including activity and runtime holds unavailable to bare Git.
use crate::{RepoContext, WorktreeInfo, lifetime::cleanup::*};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
};

// Editor buffers are process-local. Count them independently so saving one
// document cannot release another document’s protection for the same checkout.
static DIRTY: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

/// Keep one guard per unsaved buffer until the editor saves or discards it.
#[must_use]
pub struct DirtyBuffer(PathBuf);
impl DirtyBuffer {
    pub fn new(worktree: &Path) -> std::io::Result<Self> {
        let path = worktree.canonicalize()?;
        *DIRTY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(path.clone())
            .or_default() += 1;
        Ok(Self(path))
    }
}
impl Drop for DirtyBuffer {
    fn drop(&mut self) {
        let mut dirty = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = dirty.get_mut(&self.0) {
            *n -= 1;
            if *n == 0 {
                dirty.remove(&self.0);
            }
        }
    }
}

pub(super) fn runtime_holds(
    common: &Path,
    worktree: &Path,
) -> crate::error::WtResult<(bool, bool)> {
    let path = worktree
        .canonicalize()
        .map_err(|e| crate::error::WtError::io(worktree.to_owned(), e))?;
    let metadata =
        crate::lifetime::read_store::<crate::metadata::Metadata>(common, "workspace-metadata")?;
    let pinned = metadata.iter().any(|m| {
        m.host == "local" && m.pinned && (Path::new(&m.id) == worktree || Path::new(&m.id) == path)
    });
    let dirty_buffers = DIRTY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&path);
    Ok((pinned, dirty_buffers))
}

pub struct WorkspaceEvidence<'a> {
    pub id: String,
    pub repo: &'a RepoContext,
    pub tree: &'a WorktreeInfo,
    pub target: &'a str,
    pub created_ms: u64,
    pub active_ms: u64,
    pub holds: BTreeSet<Hold>,
}
impl WorkspaceEvidence<'_> {
    /// A stopped environment must not be started to obtain a Git proof.
    pub fn preview(self, policy: &Policy, now_ms: u64) -> (Verdict, Picker) {
        self.preview_with_runtime(policy, now_ms, false, false)
    }
    pub(super) fn preview_with_runtime(
        self,
        policy: &Policy,
        now_ms: u64,
        pinned: bool,
        dirty_buffers: bool,
    ) -> (Verdict, Picker) {
        let mut member = Member {
            repo: self.repo.git_common_dir.to_string_lossy().into_owned(),
            holds: self.holds,
            ..Default::default()
        };
        if self.tree.is_locked {
            member.holds.insert(Hold::GitLocked);
        }
        if !member.holds.contains(&Hold::StoppedWsl) {
            if member.inspect(self.repo, self.tree, self.target).is_err() {
                member.git_verified = false;
            }
            if !member.git_verified {
                member.holds.insert(Hold::UnknownGit);
            }
        }
        use crate::lifetime::{WorktreeOrigin::*, cleanup_origin};
        let origin = if member.git_verified {
            match cleanup_origin(&self.repo.git_common_dir, &self.tree.path) {
                Ok(origin) => origin,
                Err(_) => {
                    member.git_verified = false;
                    member.holds.insert(Hold::UnknownGit);
                    None
                }
            }
        } else {
            None
        };
        let candidate = Candidate {
            id: self.id,
            created_ms: self.created_ms,
            active_ms: self.active_ms,
            members: vec![member],
            automation: origin == Some(AutomationRun),
            worker: origin == Some(OrchestrationWorker),
            bot: origin == Some(BotWorkspace),
            ..Default::default()
        }
        .with_runtime_holds(pinned, dirty_buffers);
        let visibility = picker(true, &candidate.members[0].holds);
        let verdict =
            evaluate_cleanup_plan(&[candidate], policy, now_ms, origin == Some(BotWorkspace))
                .remove(0);
        (verdict, visibility)
    }
}

#[test]
fn prune_runtime_holds_prevent_delete() {
    let mut policy = Policy::default();
    policy.global.merged = true;
    let c = Candidate {
        id: "local:topic".into(),
        members: vec![Member {
            repo: "repo".into(),
            git_verified: true,
            merged: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    for (pinned, dirty_buffers, expected) in [
        (true, true, Err(Hold::Pinned)),
        (true, false, Err(Hold::Pinned)),
        (false, true, Err(Hold::Editor)),
        (false, false, Ok(Action::Delete)),
    ] {
        let c = c.clone().with_runtime_holds(pinned, dirty_buffers);
        assert_eq!(
            evaluate_cleanup_plan(std::slice::from_ref(&c), &policy, 7_200_000, false)[0].decision,
            expected
        );
    }
}

#![deny(unsafe_code)]
//! Host workspace cleanup, including activity and runtime holds unavailable to bare Git.
use crate::{RepoContext, WorktreeInfo, lifetime::cleanup::*};
use std::collections::BTreeSet;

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
        let visibility = picker(true, &member.holds);
        let candidate = Candidate {
            id: self.id,
            created_ms: self.created_ms,
            active_ms: self.active_ms,
            members: vec![member],
            automation: origin == Some(AutomationRun),
            worker: origin == Some(OrchestrationWorker),
            bot: origin == Some(BotWorkspace),
            ..Default::default()
        };
        let verdict =
            evaluate_cleanup_plan(&[candidate], policy, now_ms, origin == Some(BotWorkspace))
                .remove(0);
        (verdict, visibility)
    }
}

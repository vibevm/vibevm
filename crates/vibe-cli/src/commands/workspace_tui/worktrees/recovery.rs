#![deny(unsafe_code)]
//! Pre-launch scope checks and post-operation recovery (including partial removal).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::{actions::*, *};
use anyhow::{Context, ensure};
use std::path::Path;
use vibe_wt::RepoContext;

impl WorktreeJobRequest {
    pub(super) fn victims(&self) -> Vec<&WorktreeTargetRef> {
        match &self.operation {
            Operation::MergeBatch(items) => self
                .batch_targets
                .iter()
                .filter(|t| {
                    items
                        .iter()
                        .any(|i| !i.keep && i.worktree_path.as_ref() == Some(&t.canonical_path))
                })
                .collect(),
            Operation::Sleep
            | Operation::Wake
            | Operation::Create { .. }
            | Operation::Merge { keep: true, .. } => vec![],
            Operation::Remove(Removal::Recursive) => std::iter::once(&self.target)
                .chain(&self.descendants)
                .collect(),
            _ => vec![&self.target],
        }
    }
    pub(super) fn check_cwd(&self, cwd: &Path) -> Result<()> {
        ensure!(
            !self.victims().iter().any(|t| inside(cwd, t)),
            "Process cwd is inside removal scope; relaunch outside the affected worktrees"
        );
        Ok(())
    }
    pub(super) fn verified_survivor(
        &self,
    ) -> Result<(&WorktreeTargetRef, Vec<vibe_wt::WorktreeInfo>)> {
        let t = self
            .survivor
            .as_ref()
            .context("No verified surviving parent or primary checkout")?;
        let repo = RepoContext::discover(&t.canonical_path)?;
        ensure!(
            repo.git_common_dir.canonicalize()? == self.target.common_dir
                && !self.victims().iter().any(|v| inside(&t.canonical_path, v)),
            "Survivor no longer valid"
        );
        let rows = repo.list_worktrees()?;
        t.verify_checkout(&rows, false)?;
        Ok((t, rows))
    }
}
fn inside(path: &Path, t: &WorktreeTargetRef) -> bool {
    vibe_wt::canonicalize_with_parents(path)
        .starts_with(vibe_wt::strip_verbatim_prefix(&t.canonical_path))
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn guard_worktree(
        &self,
        job: &WorktreeJobRequest,
    ) -> Result<()> {
        let victims = job.victims();
        if victims.is_empty() {
            return Ok(());
        }
        ensure!(
            !self.files.is_busy() && !self.embedded_files.is_busy(),
            "Files operation in progress"
        );
        ensure!(
            !self
                .settings
                .as_ref()
                .is_some_and(|p| p.has_unsaved_changes()),
            "Save or discard Prefs changes before removal"
        );
        job.check_cwd(&Path::new(".").canonicalize()?)?;
        if [
            &self.root as &Path,
            self.files.root(0),
            self.files.root(1),
            self.embedded_files.root(0),
        ]
        .iter()
        .any(|p| victims.iter().any(|t| inside(p, t)))
        {
            job.verified_survivor()?;
        }
        Ok(())
    }
    pub(in crate::commands::workspace_tui) fn recover_worktree(
        &mut self,
        job: &WorktreeJobRequest,
    ) -> Result<()> {
        let victims = job.victims();
        let affected = |p: &Path| victims.iter().any(|v| inside(p, v));
        if ![
            self.root.as_path(),
            self.files.root(0),
            self.files.root(1),
            self.embedded_files.root(0),
        ]
        .iter()
        .any(|p| affected(p))
        {
            return Ok(());
        }
        let (s, rows) = job.verified_survivor()?;
        // A failed recursive operation may have removed only a subset. Never infer absence from exit status.
        let removed = |p: &Path| {
            victims.iter().any(|v| {
                inside(p, v)
                    && !rows
                        .iter()
                        .any(|r| r.path == v.canonical_path && !r.is_prunable)
            })
        };
        let dst = &s.canonical_path;
        if removed(&self.root) {
            self.rebind_removed_project(dst)?;
        }
        let left = self.files.root(0);
        let right = self.files.root(1);
        if removed(left) || removed(right) {
            let new = |p: &Path| {
                if removed(p) {
                    dst.clone()
                } else {
                    p.to_owned()
                }
            };
            ensure!(
                self.files.retarget_dual(new(left), new(right)),
                "Files busy during recovery"
            );
        }
        if removed(self.embedded_files.root(0)) {
            ensure!(
                self.embedded_files.retarget_left(dst.clone()),
                "Embedded Files busy during recovery"
            );
            self.worktrees.embedded_target = None;
        }
        self.worktrees.selected = self
            .worktrees
            .model
            .nodes
            .iter()
            .find(|n| n.key.path == *dst)
            .map(|n| n.key.clone());
        self.invalidate_foreground_probes();
        Ok(())
    }
}

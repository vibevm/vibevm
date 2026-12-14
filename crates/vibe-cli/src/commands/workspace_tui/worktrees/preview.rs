//! Read-only snapshots are refreshed by events, never by rendering.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
pub(super) struct CachedPreview {
    pub key: SelectionKey,
    pub text: String,
    pub report: Option<vibe_wt::PlaceQuickPreview>,
}
impl WorkspaceApp {
    pub(super) fn refresh_place_preview(&mut self) {
        let Some(key) = self.worktrees.selected.clone() else {
            self.worktrees.preview_cache = None;
            return;
        };
        let result =
            vibe_wt::inspect_place_quick_preview(&key.path, &vibe_wt::WtEnv::empty(), None);
        let (text, report) = match result {
            Ok(p) => (
                format!(
                    "{}\n{}\nBranch: {}\nDirty: {}  Ahead: {}  Behind: {}\n{}\n{}\nPhysical relocation: vwt relocate",
                    p.place_label,
                    p.worktree_path.display(),
                    p.branch.as_deref().unwrap_or("detached"),
                    p.dirty_count,
                    p.ahead_of_target,
                    p.behind_of_target,
                    p.recent_commits
                        .iter()
                        .map(|c| format!("{} {}", c.short_oid, c.subject))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    p.diffstat_summary.as_deref().unwrap_or("")
                ),
                Some(p),
            ),
            Err(e) => (format!("{e}\nPhysical relocation: vwt relocate"), None),
        };
        self.worktrees.preview_cache = Some(CachedPreview {
            key,
            text: text
                .lines()
                .map(repos::safe_text)
                .collect::<Vec<_>>()
                .join("\n"),
            report,
        });
    }
    pub(super) fn remove_clean_leaf(&mut self) -> Control<AppEvent> {
        let clean = self.worktrees.selected.as_ref().is_some_and(|k| {
            vibe_wt::classify_clean_leaf_place(&k.path, &vibe_wt::WtEnv::empty(), None)
                .is_ok_and(|v| v == vibe_wt::CleanLeafVerdict::CleanLeaf)
        });
        self.refresh_place_preview();
        let integrated = self
            .worktrees
            .preview_cache
            .as_ref()
            .and_then(|c| c.report.as_ref())
            .is_some_and(|p| p.integrated && p.ahead_of_target == 0);
        if clean && integrated {
            match self.lifecycle_request(actions::WorktreeCommand::Remove) {
                Ok(job) => {
                    self.worktree_notice("Move to trash; Ctrl+Z undo");
                    return self.submit(PendingAction::Worktree(Box::new(job)));
                }
                Err(e) => self.worktree_notice(&e.to_string()),
            }
        } else {
            self.open_lifecycle(actions::WorktreeCommand::Remove);
        }
        Control::Changed
    }
    pub(super) fn preview_undo(&mut self) {
        let cwd = self
            .worktrees
            .selected
            .as_ref()
            .map_or_else(|| self.root.clone(), |k| k.path.clone());
        match vibe_wt::run_undo(
            &cwd,
            &vibe_wt::WtEnv::empty(),
            &vibe_wt::UndoOptions {
                dry_run: true,
                ..Default::default()
            },
        ) {
            Ok(report) => {
                self.worktrees.overlay = Some(modals::WorktreeOverlay::Undo {
                    cwd,
                    op_id: report.op_id,
                    summary: report.summary,
                    state: Default::default(),
                })
            }
            Err(e) => self.worktree_notice(&e.to_string()),
        }
    }
}

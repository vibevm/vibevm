specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn set_embedded_focus(&mut self, focused: bool) {
        self.worktrees.files_focus = focused;
    }
    #[cfg(test)]
    pub(in crate::commands::workspace_tui) fn test_files_focus(&self) -> bool {
        self.worktrees.files_focus
    }
    pub(in crate::commands::workspace_tui) fn embedded_visible(&self) -> bool {
        self.active == Screen::Worktrees
            && self.worktree_prefs.right_pane_visible
            && self.worktrees.selected.is_some()
            && self.worktrees.layout.right.width > 0
    }
    pub(in crate::commands::workspace_tui) fn embedded_focused(&self) -> bool {
        self.embedded_visible() && self.worktrees.files_focus
    }
    pub(super) fn sync_embedded(&mut self) {
        let w = &mut self.worktrees;
        if w.selected != w.embedded_target
            && let Some(key) = &w.selected
            && self.embedded_files.retarget_left(key.path.clone())
        {
            w.embedded_target = Some(key.clone());
        }
    }
    pub(in crate::commands::workspace_tui) fn open_worktree_compare(&mut self) {
        let Some(key) = &self.worktrees.selected else {
            return;
        };
        match self.worktrees.model.compare_target(&key.path) {
            Ok(right) => {
                self.navigate(
                    Screen::Files,
                    NavIntent::OpenFiles {
                        left: key.path.clone(),
                        right: Some(right),
                    },
                );
            }
            Err(e) => self.worktree_notice(&e.to_string()),
        }
    }
}

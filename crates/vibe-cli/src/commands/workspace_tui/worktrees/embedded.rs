#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn set_embedded_focus(&mut self, focused: bool) {
        let w = &mut self.worktrees;
        w.dual.focus = if focused {
            w.files_slot_index().unwrap_or(0)
        } else {
            w.places_slot_index().unwrap_or(0)
        };
        w.sync_focus();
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
        if w.dual.link.linked
            && w.selected != w.embedded_target
            && let Some(key) = w.selected.clone()
            && let Some(path) = w.dual.link.follow_place(&key.path, |p| p.is_dir())
            && self.embedded_files.retarget_left(path.clone())
        {
            w.files_anchor(path);
            w.embedded_target = Some(key);
        }
        let banner = w.cursor().map(|_| {
            format!(
                "[{}]",
                if w.dual.link.linked {
                    self.lang.tr("files linked", "файлы связаны").to_owned()
                } else {
                    format!(
                        "{} {} {} {}",
                        self.lang.tr("files unlinked", "файлы отвязаны"),
                        if self.theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
                            "|"
                        } else {
                            "·"
                        },
                        w.shortcut("relink", "F3"),
                        self.lang.tr("relink", "связать")
                    )
                }
            )
        });
        self.embedded_files.set_owner_banner(banner);
        if w.dual.quick_preview && w.preview_cache.as_ref().map(|p| &p.key) != w.selected.as_ref() {
            self.refresh_place_preview();
            // Enrich the display snapshot only, never the clean-leaf removal probe.
            let w = &mut self.worktrees;
            if let Some(report) = w.preview_cache.as_mut().and_then(|c| c.report.as_mut()) {
                let lines = w.sidebar.preview_lines(report, self.lang);
                if !lines.is_empty() {
                    let mut summary = report.diffstat_summary.take().unwrap_or_default();
                    for line in lines {
                        if !summary.is_empty() {
                            summary.push('\n')
                        }
                        summary.push_str(&repos::safe_text(&line));
                    }
                    report.diffstat_summary = Some(summary);
                }
            }
        }
    }
    pub(in crate::commands::workspace_tui) fn notify_embedded_navigated(
        &mut self,
        _old: PathBuf,
        new: PathBuf,
    ) {
        let w = &mut self.worktrees;
        if let Some(key) = &w.selected {
            let root = key.path.clone();
            w.dual.link.manual_navigation(
                &root,
                if new.starts_with(&root) { &root } else { &new },
                &new,
            );
        }
        w.files_anchor(new);
        self.sync_embedded();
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

//! Prepare the destination before committing a screen or changing shell mode.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::tree::tui::ui::{Toast, ToastKind};
impl WorkspaceApp {
    pub(super) fn push_return_frame(&mut self, frame: return_stack::NavReturnFrame) {
        self.return_stack.push(frame);
    }
    pub(super) fn pop_return_frame(&mut self) -> Option<return_stack::NavReturnFrame> {
        self.return_stack.pop()
    }
    pub(super) fn rebind_removed_project(&mut self, dst: &std::path::Path) -> Result<()> {
        if self.prepare_project(dst).is_err() {
            // Plain Git checkouts have no Tree model or project settings.
            self.tree_origin = None;
            self.tree = None;
            self.settings = None;
            self.omni = Default::default();
            self.root = dst.to_owned();
            self.repos = repos::ReposState::new(self.root.clone(), None, self.offline);
        }
        Ok(())
    }
    pub(super) fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            ShellMode::Full => ShellMode::Zen,
            ShellMode::Zen => ShellMode::Full,
        };
        self.mouse.invalidate()
    }
    pub(super) fn navigate(&mut self, target: Screen, intent: NavIntent) -> bool {
        let cross = self.active != target;
        let project = matches!(intent, NavIntent::OpenProject(_));
        if (project || cross && self.active == Screen::Settings)
            && self
                .settings
                .as_ref()
                .is_some_and(|s| s.has_unsaved_changes())
        {
            self.flash = Some(Toast::new(
                self.lang.tr(
                    "Save or discard settings before switching",
                    "Сохраните или отмените изменения перед переходом",
                ),
                ToastKind::Warning,
                Duration::from_secs(4),
            ));
            return false;
        }
        if !target.available(self.tree.is_some()) && !project {
            self.flash = Some(Toast::new(
                self.lang.tr(
                    "No Vibe project in current directory · Ctrl+O: open project",
                    "В текущей директории нет проекта Vibe · Ctrl+O: открыть проект",
                ),
                ToastKind::Warning,
                Duration::from_secs(4),
            ));
            return false;
        }
        let prepared = match (target, intent) {
            (_, NavIntent::Select(item)) => search_providers::select(self, target, item),
            (Screen::Files, NavIntent::OpenFiles { left, right }) => {
                let right = right.unwrap_or_else(|| left.clone());
                if !self.files.retarget_dual(left, right) {
                    self.worktree_notice("Files is busy; comparison not opened");
                    return false;
                }
                true
            }
            (Screen::Files, NavIntent::SingleFiles(path)) => {
                if self.files.is_busy() {
                    self.worktree_notice("Files is busy");
                    return false;
                }
                self.files = FileManagerWidget::new(FileManagerMode::SinglePane, path, None);
                true
            }
            (Screen::Tree, NavIntent::OpenProject(path)) => {
                if let Err(err) = self.prepare_project(&path) {
                    self.worktree_notice(&format!("Cannot open Vibe project: {err}"));
                    return false;
                }
                true
            }
            (Screen::Worktrees, NavIntent::FocusWorktree { common_dir, path }) => {
                self.refresh_worktrees(Some((common_dir, path)))
            }
            (_, NavIntent::Plain) => match target {
                Screen::Worktrees if cross => self.refresh_worktrees(None),
                Screen::Settings => settings_screen::activate(self).is_ok(),
                Screen::Repos => {
                    self.repos.activate();
                    true
                }
                Screen::Network => {
                    self.tg.activate();
                    true
                }
                Screen::Contribute => {
                    self.activate_contrib();
                    true
                }
                _ => true,
            },
            _ => false,
        };
        if !prepared {
            self.unavailable();
            return false;
        }
        self.active = target;
        if cross {
            self.mouse.invalidate();
            if self.mode == ShellMode::Zen {
                self.mode = ShellMode::Full;
                self.flash = Some(Toast::new(
                    self.lang
                        .tr("Switched to Full mode", "Включён полный режим"),
                    ToastKind::Info,
                    Duration::from_secs(3),
                ))
            }
        }
        true
    }
}

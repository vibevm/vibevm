#![deny(unsafe_code)]
//! Prepare the destination before committing a screen or changing shell mode.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::tree::tui::ui::{Toast, ToastKind};
impl WorkspaceApp {
    pub(super) fn capture_current_return_frame(
        &self,
        reason: return_stack::NavReturnReason,
    ) -> return_stack::NavReturnFrame {
        if self.active == Screen::Worktrees {
            return self.worktrees.capture_return_frame(reason);
        }
        if self.active == Screen::Branches {
            return self.branches.capture_return_frame(reason);
        }
        return_stack::NavReturnFrame {
            screen: self.active,
            reason,
            dual: None,
            filter: if self.active == Screen::Log {
                self.log.save_filter()
            } else if self.active == Screen::Commit {
                self.commit.filter.clone()
            } else {
                String::new()
            },
            columns_mode: false,
            common_dir: self.worktrees.common_dir().cloned(),
            selected_path: Some(if self.active == Screen::Log {
                self.log.worktree_root().unwrap_or(&self.root).to_owned()
            } else if self.active == Screen::Commit {
                self.commit.worktree_root().unwrap_or(&self.root).to_owned()
            } else {
                self.root.clone()
            }),
            selected_branch: None,
            files_left: (self.active == Screen::Files).then(|| self.files.root(0).to_owned()),
            files_right: (self.active == Screen::Files).then(|| self.files.root(1).to_owned()),
            files_focus: if self.active == Screen::Files {
                self.files.focus_index()
            } else {
                0
            },
        }
    }
    pub(super) fn return_to_previous_frame(&mut self) -> bool {
        let Some(frame) = self.pop_return_frame() else {
            return false;
        };
        if self.active == Screen::Settings
            && self
                .settings
                .as_ref()
                .is_some_and(|s| s.has_unsaved_changes())
        {
            self.push_return_frame(frame);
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
        if let return_stack::NavReturnReason::Pane(slot) = frame.reason {
            let stage = &mut self.roster.pult.stage;
            stage.layout.focus(slot);
            stage.adjacent = None;
            if let Some((target, top)) = stage.log_anchor.take()
                && stage.valid(&target)
                && let Some(s) = stage.sessions.get_mut(&target.0)
                && let Some(term) = &s.terminal
                && let Ok(t) = term.lock()
            {
                s.display.scroll = t.grid().history.len().saturating_sub(top);
            }
            self.roster.inbox_active = false;
        }
        match frame.screen {
            Screen::Log => self.log.restore(
                frame
                    .selected_path
                    .clone()
                    .unwrap_or_else(|| self.root.clone()),
                &frame.filter,
            ),
            Screen::Commit => {
                self.commit.activate(
                    frame
                        .selected_path
                        .clone()
                        .unwrap_or_else(|| self.root.clone()),
                );
                self.commit.filter.clone_from(&frame.filter);
            }
            Screen::Files => {
                if let (Some(left), Some(right)) = (&frame.files_left, &frame.files_right) {
                    if !self.files.retarget_dual(left.clone(), right.clone()) {
                        self.push_return_frame(frame);
                        self.worktree_notice("Files is busy; return cancelled");
                        return false;
                    }
                    self.files.set_focus_index(frame.files_focus);
                }
            }
            Screen::Settings => {
                if settings_screen::activate(self).is_err() {
                    self.push_return_frame(frame);
                    self.unavailable();
                    return false;
                }
            }
            Screen::Worktrees => {
                self.restore_worktrees_return_frame(&frame);
                self.header_coords.slot_anchor = None;
            }
            Screen::Branches => {
                self.branches.restore_return_frame(&frame);
                self.header_coords.slot_anchor = None;
            }
            Screen::Repos => self.repos.activate(),
            Screen::Network => self.tg.activate(),
            Screen::Contribute => self.activate_contrib(),
            _ => {}
        }
        self.active = frame.screen;
        self.mouse.invalidate();
        self.refresh_header_coords();
        true
    }
    pub(super) fn return_stack_key(
        &mut self,
        key: ratatui_crossterm::crossterm::event::KeyEvent,
        captures: bool,
    ) -> Option<Control<AppEvent>> {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers as M};
        use return_stack::NavReturnReason as R;
        if key.kind != KeyEventKind::Press || captures || self.is_selector() {
            return None;
        }
        let back = self
            .shell_action(&Event::Key(key), false)
            .is_some_and(|a| a.name() == "return");
        let escape = key.code == KeyCode::Esc
            && key.modifiers == M::NONE
            && self.return_stack.peek().is_some_and(|f| {
                self.active == Screen::Files && f.reason == R::OpenInFiles && !self.files.captures()
                    || self.active == Screen::Repos
                        && f.reason == R::AboveRepoToRepos
                        && !self.repos.captures_keys()
            });
        if (back || escape) && self.return_to_previous_frame() {
            Some(Control::Changed)
        } else {
            None
        }
    }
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
        if self.editor_zen() {
            return;
        }
        self.mode = match self.mode {
            ShellMode::Full => ShellMode::FullScreen,
            ShellMode::FullScreen => ShellMode::Full,
        };
        self.mouse.invalidate()
    }
    pub(super) fn navigate(&mut self, target: Screen, intent: NavIntent) -> bool {
        let cross = self.active != target;
        if cross && target == Screen::Agents {
            self.roster.inbox_active = false;
        }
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
        use return_stack::NavReturnReason as R;
        let reason = if cross {
            match &intent {
                NavIntent::OpenFiles { .. } | NavIntent::SingleFiles(_) => Some(R::OpenInFiles),
                NavIntent::OpenProject(_) => Some(R::OpenProjectTree),
                NavIntent::Select(_) => Some(R::SearchJump),
                NavIntent::FocusWorktree { .. } if self.active == Screen::Files => {
                    Some(R::FileToWorktree)
                }
                NavIntent::FocusWorktree { .. } if self.active == Screen::Branches => {
                    Some(R::BranchPlaceSwitch)
                }
                NavIntent::FocusWorktree { .. } => Some(R::SearchJump),
                NavIntent::OpenCommit(_) => Some(R::OpenCommit),
                NavIntent::Plain => None,
            }
        } else {
            None
        };
        let auto_frame = reason.map(|r| self.capture_current_return_frame(r));
        let prepared = match (target, intent) {
            (Screen::Commit, NavIntent::OpenCommit(path)) => {
                self.commit.activate(path);
                true
            }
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
                Screen::Branches => {
                    self.branches.start_refresh(&self.root);
                    true
                }
                Screen::Log => {
                    self.log.activate(self.root.clone());
                    true
                }
                Screen::Commit => {
                    self.commit.activate(self.root.clone());
                    true
                }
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
        if let Some(frame) = auto_frame {
            self.push_return_frame(frame);
        }
        self.active = target;
        if cross {
            self.mouse.invalidate();
            if self.mode == ShellMode::FullScreen {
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

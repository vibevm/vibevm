#![deny(unsafe_code)]
//! Mouse input uses only the last rendered frame; keyboard handlers own actions.

use super::{AppEvent, Screen, WorkspaceApp};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use anyhow::Result;
use rat_salsa::Control;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind,
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct MouseState {
    pub hits: HitMap,
    pub hovered: Option<HitTarget>,
    last_click: Option<(HitTarget, Instant)>,
}

impl MouseState {
    /// Keep a row click across redraws, but never across keyboard/resize changes.
    pub(super) fn invalidate(&mut self) {
        self.hits.clear();
        self.hovered = None;
        self.last_click = None;
    }

    fn double_click(&mut self, target: HitTarget, now: Instant) -> bool {
        let double = matches!(
            target,
            HitTarget::Row { .. } | HitTarget::ContribNested { toggle: false, .. }
        ) && self.last_click.is_some_and(|(previous, when)| {
            previous == target && now.saturating_duration_since(when) <= Duration::from_millis(400)
        });
        self.last_click = if double { None } else { Some((target, now)) };
        double
    }
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Option<Result<Control<AppEvent>>> {
    let Event::Mouse(mouse) = event else {
        return None;
    };
    if !app.navigation_open()
        && !app.help.open
        && !app.jobs_open()
        && !app.cache_open()
        && !app.composer_open()
        && app.project_picker.is_none()
        && let Some(result) = app.worktree_mouse(event)
    {
        return Some(Ok(result));
    }
    let target = app.mouse.hits.hit(mouse.column, mouse.row);
    if mouse.kind == MouseEventKind::Moved {
        let hovered = target.filter(|t| *t != HitTarget::Block);
        let changed = app.mouse.hovered != hovered;
        app.mouse.hovered = hovered;
        return Some(Ok(if changed {
            Control::Changed
        } else {
            Control::Continue
        }));
    }
    let click = mouse.kind == MouseEventKind::Down(MouseButton::Left);
    let wheel = matches!(
        mouse.kind,
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
    );
    if !click && !wheel {
        return Some(Ok(Control::Continue));
    }
    let Some(target) = target else {
        app.mouse.last_click = None;
        return Some(Ok(Control::Continue));
    };
    if target == HitTarget::Block {
        app.mouse.last_click = None;
        return Some(Ok(Control::Continue));
    }
    let result = activate(app, target, wheel, mouse.kind);
    if matches!(result, Some(Ok(Control::Changed | Control::Quit))) {
        app.mouse.hits.clear();
        app.mouse.hovered = None;
    }
    result
}

fn activate(
    app: &mut WorkspaceApp,
    target: HitTarget,
    wheel: bool,
    kind: MouseEventKind,
) -> Option<Result<Control<AppEvent>>> {
    if app.is_selector()
        && !matches!(
            target,
            HitTarget::Key(_, _) | HitTarget::SearchTab(_) | HitTarget::DismissToast
        )
    {
        return Some(Ok(app.inspection_only()));
    }
    if wheel {
        app.mouse.last_click = None;
        let pane = match target {
            HitTarget::Row { pane, .. }
            | HitTarget::Pane(pane)
            | HitTarget::ToggleRow { pane, .. } => Some(pane),
            HitTarget::Field { .. } => Some(1),
            HitTarget::ContribNested { .. } => Some(0),
            _ => None,
        };
        if pane.is_some_and(|pane| focus(app, pane)) {
            let code = if kind == MouseEventKind::ScrollDown {
                KeyCode::Down
            } else {
                KeyCode::Up
            };
            return Some(key(app, code, KeyModifiers::NONE));
        }
        return Some(Ok(Control::Continue));
    }
    let double = app.mouse.double_click(target, Instant::now());
    let result = match target {
        HitTarget::QuitStop => {
            if app.active == Screen::Agents && !app.roster.pult.stage.captures() {
                app.roster.pult.stage.quit_prompt();
            }
            return Some(Ok(Control::Changed));
        }
        HitTarget::SessionBatch(restart) => {
            if app.active == Screen::Agents && !app.roster.pult.stage.captures() {
                app.roster.pult.stage.batch_prompt(restart);
            }
            Ok(Control::Changed)
        }
        HitTarget::SearchTab(i) => {
            if app.omni.search.is_open() {
                app.omni.search.mouse_tab(i);
            }
            Ok(Control::Changed)
        }
        HitTarget::WriteGate { prompt, approve } => Ok(app.job_mouse_gate(prompt, approve)),
        HitTarget::Danger { prompt, approve } => {
            if app.cache_open() {
                app.focus_cache_danger(prompt, approve);
                Ok(Control::Changed)
            } else if let Some(result) = app.job_mouse_danger(prompt, approve) {
                Ok(result)
            } else {
                match app.active {
                    Screen::Repos => {
                        app.repos.mouse_danger(prompt, approve, app.lang);
                        if let Some(action) = app.repos.take_action() {
                            return Some(Ok(app.submit(super::PendingAction::Repo(action))));
                        }
                    }
                    Screen::Network => {
                        if let Some(action) = app.tg.mouse_danger(prompt, approve) {
                            return Some(Ok(app.submit(super::PendingAction::Tg(action))));
                        }
                    }
                    _ => {}
                }
                Ok(Control::Changed)
            }
        }
        HitTarget::RepoForm { index, option } => {
            app.repos.mouse_form(index, option, app.lang);
            if let Some(action) = app.repos.take_action() {
                Ok(app.submit(super::PendingAction::Repo(action)))
            } else {
                Ok(Control::Changed)
            }
        }
        HitTarget::PackageField(index) => {
            app.repos.mouse_package(index, None, app.lang);
            Ok(Control::Changed)
        }
        HitTarget::PackageDialog(approve) => {
            app.repos.mouse_package(0, Some(approve), app.lang);
            if let Some(batch) = app.repos.take_profile_batch() {
                return Some(Ok(app.submit(super::PendingAction::ProfileBatch(batch))));
            }
            Ok(Control::Changed)
        }
        HitTarget::RepoMenu(index) => {
            app.repos.mouse_menu(index, app.lang);
            if let Some(action) = app.repos.take_action() {
                Ok(app.submit(super::PendingAction::Repo(action)))
            } else {
                Ok(Control::Changed)
            }
        }
        HitTarget::UnsavedSettings(i) => {
            if app.active == Screen::Settings
                && app
                    .settings
                    .as_mut()
                    .is_some_and(|s| s.mouse_unsaved_choice(i))
            {
                key(app, KeyCode::Enter, KeyModifiers::NONE)
            } else {
                Ok(Control::Continue)
            }
        }
        HitTarget::DismissToast => {
            app.dismiss_toasts();
            Ok(Control::Changed)
        }
        HitTarget::Key(code, modifiers) => key(app, code, modifiers),
        HitTarget::Pane(pane) => Ok(if focus(app, pane) {
            Control::Changed
        } else {
            Control::Continue
        }),
        HitTarget::Row { pane, index } | HitTarget::ToggleRow { pane, index } => {
            if !select(app, pane, index) {
                return Some(Ok(Control::Continue));
            }
            if matches!(target, HitTarget::ToggleRow { .. }) {
                key(app, KeyCode::Char(' '), KeyModifiers::NONE)
            } else if double && !matches!(pane, 10 | 11 | 14..=16) {
                let code = if pane == 30 {
                    KeyCode::Enter
                } else {
                    match app.active {
                        Screen::Contribute if pane == 0 => KeyCode::Char(' '),
                        Screen::Contribute => KeyCode::Char('t'),
                        Screen::Network => app.tg.mouse_open_key(),
                        _ => KeyCode::Enter,
                    }
                };
                key(app, code, KeyModifiers::NONE)
            } else {
                Ok(Control::Changed)
            }
        }
        HitTarget::Field { index, option } => {
            let changed = app.active == Screen::Settings
                && app
                    .settings
                    .as_mut()
                    .is_some_and(|settings| settings.mouse_field(index, option));
            Ok(if changed {
                Control::Changed
            } else {
                Control::Continue
            })
        }
        HitTarget::SettingsAction(action) => {
            let event = if app.active == Screen::Settings {
                app.settings
                    .as_mut()
                    .and_then(|settings| settings.mouse_action_key(action))
            } else {
                None
            };
            if let Some(event) = event {
                key(app, event.code, event.modifiers)
            } else {
                Ok(Control::Continue)
            }
        }
        HitTarget::ContribNested {
            area,
            index,
            toggle,
        } => {
            if app.active != Screen::Contribute
                || !app.contrib.mouse_nested(area, index, toggle, app.lang)
            {
                Ok(Control::Continue)
            } else if double {
                key(app, KeyCode::Char('t'), KeyModifiers::NONE)
            } else {
                Ok(Control::Changed)
            }
        }
        HitTarget::ContribModal {
            focus,
            index,
            activate,
        } => Ok(
            if app.active == Screen::Contribute
                && app.contrib.mouse_modal(focus, index, activate, app.lang)
            {
                Control::Changed
            } else {
                Control::Continue
            },
        ),
        HitTarget::ContribSwitch(index) => Ok(
            if app.active == Screen::Contribute && app.contrib.mouse_switch(index) {
                Control::Changed
            } else {
                Control::Continue
            },
        ),
        HitTarget::Block => Ok(Control::Continue),
    };
    Some(result)
}

fn key(
    app: &mut WorkspaceApp,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> Result<Control<AppEvent>> {
    super::shell::handle(&Event::Key(KeyEvent::new(code, modifiers)), app)
}

fn focus(app: &mut WorkspaceApp, pane: u8) -> bool {
    if let Some(result) = app.job_mouse_focus(pane) {
        return result;
    }
    if app.cache_open() {
        return app.focus_cache(pane);
    }
    if pane == 30 {
        return app.omni.search.is_open();
    }
    match app.active {
        Screen::Files
        | Screen::Worktrees
        | Screen::Agents
        | Screen::Projects
        | Screen::Bookmarks
        | Screen::Commit
        | Screen::Log
        | Screen::Branches => false,
        Screen::Repos => app.repos.mouse_focus(pane),
        Screen::Network => app.tg.mouse_focus(pane),
        Screen::Contribute => app.contrib.mouse_focus(pane),
        Screen::Tree => {
            pane == 0
                && app.tree.as_ref().is_some_and(|tree| {
                    !tree.modal_open
                        && tree.search.is_none()
                        && tree.menu.is_none()
                        && !tree.confirm_quit
                        && tree.copy_settings.is_none()
                        && tree.file_dest.is_none()
                })
        }
        Screen::Settings => app
            .settings
            .as_mut()
            .is_some_and(|settings| settings.mouse_focus(pane)),
    }
}

fn select(app: &mut WorkspaceApp, pane: u8, index: usize) -> bool {
    if let Some(result) = app.job_mouse_select(pane, index) {
        return result;
    }
    if app.cache_open() {
        return app.select_cache(pane, index);
    }
    if pane == 30 {
        if app.omni.search.is_open() && index < app.omni.search.matches.len() {
            app.omni.search.selected = index;
            return true;
        }
        return false;
    }
    match app.active {
        Screen::Files
        | Screen::Worktrees
        | Screen::Agents
        | Screen::Projects
        | Screen::Bookmarks
        | Screen::Commit
        | Screen::Log
        | Screen::Branches => false,
        Screen::Repos => app.repos.mouse_select(pane, index),
        Screen::Network => app.tg.mouse_select(pane, index),
        Screen::Contribute => app.contrib.mouse_select(pane, index),
        Screen::Settings => app
            .settings
            .as_mut()
            .is_some_and(|settings| settings.mouse_select(pane, index)),
        Screen::Tree => {
            if !focus(app, pane) {
                return false;
            }
            let Some(tree) = app.tree.as_mut() else {
                return false;
            };
            if index >= tree.rows.len() {
                return false;
            }
            tree.table.select(Some(index));
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_core::layout::Rect;
    use ratatui_crossterm::crossterm::event::MouseEvent;

    fn event(kind: MouseEventKind) -> Event {
        Event::Mouse(MouseEvent {
            kind,
            column: 3,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })
    }

    #[test]
    fn hover_only_redraws_when_target_changes_and_overlays_block_every_screen() {
        let root = tempfile::tempdir().unwrap();
        let mut app = WorkspaceApp::new(Screen::Repos, None, root.path().into(), None, true);
        for screen in [
            Screen::Tree,
            Screen::Repos,
            Screen::Network,
            Screen::Contribute,
            Screen::Settings,
        ] {
            app.active = screen;
            app.mouse.invalidate();
            app.mouse
                .hits
                .push(Rect::new(0, 0, 10, 10), HitTarget::Pane(0));
            assert!(matches!(
                handle(&event(MouseEventKind::Moved), &mut app),
                Some(Ok(Control::Changed))
            ));
            assert!(matches!(
                handle(&event(MouseEventKind::Moved), &mut app),
                Some(Ok(Control::Continue))
            ));
            app.mouse.hits.block(Rect::new(0, 0, 10, 10));
            assert!(matches!(
                handle(&event(MouseEventKind::Down(MouseButton::Left)), &mut app),
                Some(Ok(Control::Continue))
            ));
            assert_eq!(app.active, screen);
            assert_eq!(app.mouse.hits.hit(3, 3), Some(HitTarget::Block));
        }
    }

    #[test]
    fn wheel_routes_to_hovered_network_tree_and_releases_cannot_replay_actions() {
        let root = tempfile::tempdir().unwrap();
        let mut app = WorkspaceApp::new(Screen::Network, None, root.path().into(), None, true);
        app.mouse
            .hits
            .push(Rect::new(0, 0, 10, 10), HitTarget::Pane(0));
        assert!(
            handle(&event(MouseEventKind::ScrollDown), &mut app)
                .unwrap()
                .is_ok()
        );
        assert_eq!(app.active, Screen::Network);
        app.mouse.hits.push(
            Rect::new(0, 0, 10, 10),
            HitTarget::Key(KeyCode::Char(Screen::Repos.digit()), KeyModifiers::NONE),
        );
        assert!(matches!(
            handle(&event(MouseEventKind::Up(MouseButton::Left)), &mut app),
            Some(Ok(Control::Continue))
        ));
        assert_eq!(app.active, Screen::Network);
        assert!(
            handle(&event(MouseEventKind::Down(MouseButton::Left)), &mut app)
                .unwrap()
                .is_ok()
        );
        assert_eq!(app.active, Screen::Repos);
        assert!(matches!(
            handle(&event(MouseEventKind::Down(MouseButton::Left)), &mut app),
            Some(Ok(Control::Continue))
        ));
    }

    #[test]
    fn double_click_is_same_row_within_window_and_not_triple_activation() {
        let mut state = MouseState::default();
        let now = Instant::now();
        let row = HitTarget::Row { pane: 0, index: 3 };
        assert!(!state.double_click(row, now));
        assert!(state.double_click(row, now + Duration::from_millis(400)));
        assert!(!state.double_click(row, now + Duration::from_millis(410)));
        assert!(!state.double_click(row, now + Duration::from_millis(900)));
        assert!(!state.double_click(
            HitTarget::Row { pane: 1, index: 3 },
            now + Duration::from_millis(901)
        ));
    }

    #[test]
    fn commands_never_double_activate_and_invalidation_forgets_rows() {
        let mut state = MouseState::default();
        let now = Instant::now();
        let command = HitTarget::Key(KeyCode::Enter, KeyModifiers::NONE);
        assert!(!state.double_click(command, now));
        assert!(!state.double_click(command, now));
        let row = HitTarget::Row { pane: 0, index: 0 };
        assert!(!state.double_click(row, now));
        state.invalidate();
        assert!(!state.double_click(row, now));
    }
}

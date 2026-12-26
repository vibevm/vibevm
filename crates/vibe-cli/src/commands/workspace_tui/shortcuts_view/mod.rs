#![deny(unsafe_code)]
use super::{AppEvent, Screen, UiLang, WorkspaceApp, actions_catalog::*};
use crate::commands::tree::tui::theme::Theme;
use rat_salsa::Control;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
use std::time::{Duration, Instant};
use vibe_actions::{ActionAddr, Capability, Ctx, format_chord, normalize_key_query};
pub(super) mod aliases;
mod edit;
mod edit_render;
mod execute;
pub(super) use execute::event;
mod press_keys;
mod query;
mod render;
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShortcutsHost {
    #[default]
    HelpModal,
    SettingsPage,
}
pub(super) struct Entry {
    pub(super) addr: ActionAddr,
    pub(super) name: String,
    pub(super) scope: String,
    pub(super) keys: String,
    haystack: String,
    pub(super) bindings: Vec<String>,
    pub(super) group: usize,
    pub(super) note: String,
    pub(super) disabled: bool,
    modified: bool,
    defaults: String,
}
#[derive(Clone, Copy)]
enum Row {
    Heading(usize),
    Item(usize),
}
#[derive(Default)]
pub(super) struct ShortcutsView {
    host: ShortcutsHost,
    only_modified: bool,
    dialog: Option<edit::EditDialog>,
    buttons: Vec<(Rect, edit::Command)>,
    screen: Option<Screen>,
    entries: Vec<Entry>,
    rows: Vec<Row>,
    query: String,
    press: bool,
    notice: bool,
    issue_banner: Option<String>,
    issue_path: Option<String>,
    revision: u64,
    selected: usize,
    offset: usize,
    frame: Rect,
    table: Rect,
    toggle: Rect,
    search: Rect,
    probe: Rect,
    click: Option<(usize, Instant)>,
}
impl ShortcutsView {
    pub(super) fn action_entries(app: &WorkspaceApp) -> Vec<Entry> {
        Self::new(app, ShortcutsHost::HelpModal).entries
    }
    pub(super) fn set_query(&mut self, q: &str) {
        self.press = false;
        q.clone_into(&mut self.query);
        self.filter();
    }
    pub(super) fn ready(&self) -> bool {
        self.screen.is_some()
    }
    pub(super) fn contains(&self, x: u16, y: u16) -> bool {
        self.frame.contains((x, y).into())
    }
    fn selected(&self) -> Option<&Entry> {
        match self.rows.get(self.selected)? {
            Row::Item(i) => self.entries.get(*i),
            _ => None,
        }
    }
    fn step(&mut self, delta: isize) {
        for _ in 0..delta.unsigned_abs() {
            let mut pos = self.selected;
            loop {
                let Some(next) = pos.checked_add_signed(delta.signum()) else {
                    return;
                };
                pos = next;
                match self.rows.get(pos) {
                    Some(Row::Heading(_)) => continue,
                    Some(Row::Item(_)) => {
                        self.selected = pos;
                        break;
                    }
                    None => return,
                }
            }
        }
    }
}

pub(super) fn run_action(
    app: &mut WorkspaceApp,
    addr: &ActionAddr,
    other_screen: bool,
) -> anyhow::Result<Control<AppEvent>> {
    execute::run(app, addr, other_screen)
}

enum Effect {
    Stay,
    Close,
    Run,
    Probe,
    Search,
}
pub(super) fn refresh(app: &mut WorkspaceApp, modal: bool) {
    let (old, host) = if modal {
        (&app.help.modal, ShortcutsHost::HelpModal)
    } else {
        (&app.help.page, ShortcutsHost::SettingsPage)
    };
    if old.ready() && old.revision == app.user_keymap.revision {
        return;
    }
    let mut view = ShortcutsView::new(app, host);
    if old.ready() {
        view.press = old.press;
        view.only_modified = old.only_modified;
        view.query.clone_from(&old.query);
        view.filter();
        if let Some(selected) = old.selected()
            && let Some(i) = view
                .rows
                .iter()
                .position(|row| matches!(row,Row::Item(i) if view.entries[*i].addr==selected.addr))
        {
            view.selected = i;
        }
    }
    if modal {
        app.help.modal = view;
    } else {
        app.help.page = view;
    }
}

pub(super) fn handle(
    event: &Event,
    app: &mut WorkspaceApp,
    modal: bool,
) -> anyhow::Result<Control<AppEvent>> {
    refresh(app, modal);
    if !modal
        && matches!(event,Event::Mouse(m) if matches!(m.kind,MouseEventKind::Down(_)))
        && let Some(s) = &mut app.settings
    {
        s.form_focused = true;
    }
    let view = if modal {
        &mut app.help.modal
    } else {
        &mut app.help.page
    };
    let effect = view.edit_input(event, &app.actions, &mut app.user_keymap, app.lang);
    if view.revision != app.user_keymap.revision {
        refresh(app, modal);
    }
    execute::apply(app, effect, modal)
}

#[cfg(test)]
mod captures_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod edit_tests;

#[cfg(test)]
mod effect_witness_shortcuts;

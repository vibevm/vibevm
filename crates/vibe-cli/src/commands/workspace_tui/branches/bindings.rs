#![deny(unsafe_code)]
use super::super::log::live_keys::LiveKeys;
use super::*;
use vibe_actions::Keymap;

pub(super) const GROUP: &str = "vibe.branches";
impl BranchesState {
    pub(in crate::commands::workspace_tui) fn set_keymap(
        &mut self,
        defaults: &Keymap,
        effective: &Keymap,
    ) {
        self.keys = LiveKeys::new(GROUP, defaults, effective);
    }
    pub(super) fn shortcut(&self, name: &str, fallback: &str) -> String {
        self.keys.label(GROUP, name, fallback)
    }
}

#[test]
fn live_shortcut_dispatch_and_label() {
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut state: BranchesState = BranchesState::new(Default::default());
    let (defaults, effective) = super::super::log::live_keys::rebound(GROUP, "menu");
    state.set_keymap(&defaults, &effective);
    let key = KeyEvent::new(KeyCode::F(2), KeyModifiers::NONE);
    state.handle_key(key, false);
    assert!(!state.overlay.is_some());
    let area = Rect::new(0, 0, 180, 28);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let text = buf
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(
        text.contains("F12") && !text.contains("F2: actions"),
        "{text}"
    );
    let key = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
    state.handle_key(key, false);
    assert!(state.overlay.is_some());
    state.draw_overlay(area, &mut buf, &Theme::default(), UiLang::En, 3, false);
    let menu = buf.content().iter().map(|c| c.symbol()).collect::<String>();
    assert!(!menu.contains("F2 / F9"));
}

use ratatui_crossterm::crossterm::event::KeyEvent;
pub(super) const SNAP: &str = "vibe.branches.snapshot";
impl BranchesState {
    pub(super) fn translate(&self, key: KeyEvent) -> Option<KeyEvent> {
        let viewer = self.snapshot_viewer.is_some();
        self.keys.event(key, |addr| {
            if viewer && self.dual.focus == 1 {
                addr.group() == SNAP
            } else if viewer && addr.group() == SNAP {
                addr.name() == "close"
            } else {
                addr.group() == GROUP && (!viewer || addr.name() != "cancel")
            }
        })
    }
    pub(super) fn bar(&self) -> String {
        format!(
            "{}: files · {}: place · {}: actions",
            self.shortcut("files", "F3"),
            self.shortcut("switch", "F6"),
            self.shortcut("menu", "F2")
        )
    }
    pub(super) fn place_banner(&self, home: Option<&BranchHome>) -> String {
        let files = self.shortcut("files", "F3");
        match home {
            Some(BranchHome::Shelved) => format!(
                "shelved — no active place ({files}: read-only snapshot · {}: open in place)",
                self.shortcut("switch", "F6")
            ),
            Some(BranchHome::RemoteOnly { .. }) => {
                format!("remote only — no local place ({files}: read-only snapshot)")
            }
            _ => String::new(),
        }
    }
}

impl BranchesState {
    pub(super) fn menu(
        &self,
        area: ratatui_core::layout::Rect,
        buf: &mut ratatui_core::buffer::Buffer,
        theme: &Theme,
        lang: UiLang,
        row: usize,
        selector_mode: bool,
    ) {
        use ratatui_core::text::Line;
        use slot_engine::actions::{ActionContext, draw_action_menu, resolve_actions};
        let ctx = ActionContext { selector_mode };
        let actions = resolve_actions(ctx);
        let labels: Vec<_> = actions
            .iter()
            .map(|action| {
                self.keys
                    .default_label(GROUP, action.id.key(), action.shortcut)
            })
            .collect();
        if labels
            .iter()
            .zip(&actions)
            .all(|(label, a)| label == a.shortcut)
        {
            return draw_action_menu(
                area,
                buf,
                theme,
                lang,
                "Actions · Branches",
                ActionContext { selector_mode },
                row,
            );
        }
        let inner = crate::commands::tree::tui::ui::Window::centered(
            area,
            buf,
            Line::styled(" Actions · Branches ", theme.title()),
            area.width.min(92),
            area.height.min(actions.len() as u16 + 2),
            theme,
        );
        let start = row.saturating_sub(inner.height.saturating_sub(1) as usize);
        for (i, a) in actions
            .iter()
            .enumerate()
            .skip(start)
            .take(inner.height as usize)
        {
            let style = if row == i {
                theme.row_selection()
            } else if a.enabled {
                theme.text()
            } else {
                theme.dim()
            };
            render::line(
                inner,
                (i - start) as u16,
                buf,
                style,
                &format!("{:<24}{}", labels[i], lang.tr(a.label_en, a.label_ru)),
            );
        }
    }
}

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
        self.comparison.set_keymap(defaults, effective);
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
    pub(super) fn hints(
        &self,
        area: ratatui_core::layout::Rect,
        buf: &mut ratatui_core::buffer::Buffer,
        theme: &Theme,
        l: UiLang,
    ) {
        use modals::hint;
        let files = self.shortcut("files", "F3");
        let switch = self.shortcut("switch", "F6");
        let menu = self.shortcut("menu", "F2");
        let focus = self.shortcut("focus", "Tab");
        let preview = self.shortcut("preview", "Space");
        let mut entries = vec![
            hint(&files, l.tr("Files", "Файлы"), 0),
            hint(&switch, l.tr("Place", "Место"), 1),
            hint(&menu, l.tr("actions", "Действия"), 2),
            hint(&focus, l.tr("Focus", "Фокус"), 3),
            hint("?", l.tr("Help", "Справка"), 0),
        ];
        if self.dual.quick_preview {
            entries.insert(0, hint(&preview, l.tr("Close", "Закрыть"), 0));
        }
        crate::commands::tree::tui::ui::system::hint_bar::HintBar::paint(
            area, &entries, false, theme, buf,
        );
    }
    pub(super) fn place_banner(
        &self,
        home: Option<&BranchHome>,
        l: UiLang,
        theme: &Theme,
    ) -> String {
        let files = self.shortcut("files", "F3");
        let switch = self.shortcut("switch", "F6");
        let snapshot = l.tr("read-only snapshot", "снимок только для чтения");
        let text = match home {
            Some(BranchHome::Shelved) => format!(
                "{} ({files}: {snapshot} · {switch}: {})",
                l.tr("shelved — no active place", "отложена — нет рабочего места"),
                l.tr("open in place", "открыть в месте")
            ),
            Some(BranchHome::RemoteOnly { .. }) => format!(
                "{} ({files}: {snapshot})",
                l.tr(
                    "remote only — no local place",
                    "только на удалённом — нет локального места"
                )
            ),
            _ => String::new(),
        };
        crate::commands::tree::tui::ui::system::wrap::display(&text, theme.tier()).into_owned()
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
        use crate::commands::tree::tui::ui::system::wrap;
        let title = wrap::display(
            lang.tr("Actions · Branches", "Действия · Ветки"),
            theme.tier(),
        );
        slot_engine::actions::draw_mapped_menu(
            area,
            buf,
            theme,
            lang,
            &title,
            slot_engine::actions::ActionContext { selector_mode },
            row,
            |action| {
                self.keys
                    .default_label(GROUP, action.id.key(), action.shortcut)
            },
        );
    }
}

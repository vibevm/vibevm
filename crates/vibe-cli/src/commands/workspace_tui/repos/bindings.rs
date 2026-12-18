#![deny(unsafe_code)]
use super::super::log::live_keys::LiveKeys;
use super::*;
use vibe_actions::Keymap;

pub(super) const GROUP: &str = "vibe.repos";
impl ReposState {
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
    let mut state: ReposState = ReposState::synthetic(vec![], vec![]);
    let (defaults, effective) = super::super::log::live_keys::rebound(GROUP, "filter");
    state.set_keymap(&defaults, &effective);
    let key = KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE);
    state.handle(key, UiLang::En);
    assert!(!state.searching);
    let area = Rect::new(0, 0, 180, 28);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let text = buf
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(text.contains("F12") && !text.contains("/ Filter"), "{text}");
    let key = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
    state.handle(key, UiLang::En);
    assert!(state.searching);
}

use actions::ActionKind;
pub(super) const MENU: &str = "vibe.repos.menu";
const PACKAGES: &str = "vibe.repos.packages";
impl ReposState {
    /// The shell owns the transition back to Tree, not the card editor.
    pub(in crate::commands::workspace_tui) fn tree_shortcut(&self, key: KeyEvent) -> bool {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
        self.navigable_card()
            && self
                .keys
                .event(key, |a| a.group() == GROUP && a.name() == "tree")
                .is_some_and(|k| {
                    k.kind == KeyEventKind::Press
                        && k.modifiers == KeyModifiers::NONE
                        && k.code == KeyCode::Char('g')
                })
    }
    pub(super) fn translate(&self, key: KeyEvent) -> Option<KeyEvent> {
        let menu = self.menu_selection.is_some();
        self.keys.event(key, |addr| match addr.group() {
            GROUP if menu => addr.name() == "copy",
            GROUP => match addr.name() {
                "info" => self.pane == Pane::Repos,
                "tree" => self.navigable_card(),
                _ => true,
            },
            PACKAGES => menu || self.pane == Pane::Packages,
            MENU => menu || addr.name() != "share",
            _ => false,
        })
    }
    pub(super) fn menu_label(&self, kind: ActionKind) -> String {
        use ratatui_crossterm::crossterm::event::KeyCode;
        let fallback = match kind.shortcut() {
            KeyCode::Char(' ') => "Space".to_owned(),
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Delete => "Del".to_owned(),
            code => format!("{code:?}"),
        };
        let group = if kind == ActionKind::Import {
            PACKAGES
        } else {
            MENU
        };
        self.keys.label(group, &kind.action_name(), &fallback)
    }
    pub(super) fn legend(&self, text: &str) -> String {
        text.split(" · ")
            .map(|part| {
                let Some((key, desc)) = part.split_once(' ') else {
                    return part.to_owned();
                };
                let label = match key {
                    "Enter" => self.shortcut("open", key),
                    "s" => self.shortcut("share", key),
                    "a/F2" => self.shortcut("menu", key),
                    "p" => self.menu_label(ActionKind::Publish),
                    "I" => self.menu_label(ActionKind::Install),
                    "/" => self.shortcut("filter", key),
                    _ => return part.to_owned(),
                };
                format!("{label} {desc}")
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub(super) fn copy_label(&self, lang: UiLang) -> String {
        format!(
            "{:>5}  {}",
            self.shortcut("copy", "F5"),
            lang.tr("Dual-pane copy / Cherry-pick", "Две панели / Копирование")
        )
    }
}

#[test]
fn browser_shadows_import_and_archive_but_menu_does_not() {
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
    let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    let (defaults, archive) = super::super::log::live_keys::rebound(MENU, "share");
    let mut state = profile_nav_fixture(false);
    state.pane = Pane::Repos;
    state.set_keymap(&defaults, &archive);
    state.handle(key('s'), UiLang::En);
    assert!(state.profile.share.take().is_some());
    state.menu_selection = Some(0);
    state.handle(key('s'), UiLang::En);
    assert_eq!(state.menu_selection, Some(0));
    assert_eq!(state.menu_label(ActionKind::Share), "F12");
    state.menu_selection = None;
    let (_, import) = super::super::log::live_keys::rebound(PACKAGES, "import");
    state.set_keymap(&defaults, &import);
    state.handle(key('i'), UiLang::En);
    assert!(state.profile.repo_card.is_some());
    state.handle(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), UiLang::En);
    assert!(!state.profile.active());
    state.pane = Pane::Packages;
    state.handle(key('i'), UiLang::En);
    assert!(state.form.is_none());
    state.handle(
        KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE),
        UiLang::En,
    );
    assert!(state.form.is_some());
}

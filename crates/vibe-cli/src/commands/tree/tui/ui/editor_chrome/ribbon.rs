#![deny(unsafe_code)]
use super::{
    all_commands::Catalog,
    contribution::{
        CaretContext, EditorShellContribution, RibbonCommandSpec as Command, RibbonTabSpec as Tab,
    },
    ribbon_tabs::{ribbon_tabs, submenu, tr},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{keymap_bridge::event_to_key, settings::page_prefs::RibbonMode},
    workspace_tui::actions_catalog::WorkspaceActionBundle,
};
use RibbonFocus::*;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
use std::time::{Duration, Instant};
use vibe_actions::ActionAddr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RibbonFocus {
    Inactive,
    TabStrip,
    TabBody { item_idx: usize },
    Dropdown { item_idx: usize, sub_idx: usize },
    StyleGallery { idx: usize },
    FileMenu { idx: usize },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RibbonEvent {
    Ignored,
    Consumed,
    Swallowed,
    OpenSearchActions,
    Invoke(ActionAddr),
    SetWidthPreset(Option<u16>),
    SetMarginPreset(MarginPreset),
    Mode(RibbonMode),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarginPreset {
    Normal,
    Narrow,
    Wide,
    Compact,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RibbonHit {
    Tab(usize),
    Item(usize),
    Sub(usize),
    Style(usize),
    All,
    Collapse,
    Entry,
}
pub(super) const MODES: [RibbonMode; 4] = [
    RibbonMode::Full,
    RibbonMode::Compact,
    RibbonMode::Tabs,
    RibbonMode::Hidden,
];
pub(super) const COLLAPSE: usize = usize::MAX;
#[derive(Clone, Debug, Default)]
pub(crate) struct RibbonToggleState {
    /// Action names (e.g. mode.live, bold, one) or complete action addresses.
    pub pressed_actions: Vec<String>,
    pub in_code_injection: bool,
    pub size_locked: bool,
    pub active_lang: String,
    pub text_width: u16,
    pub clamped_width: Option<u16>,
    pub is_dirty: bool,
}
impl RibbonToggleState {
    pub(super) fn pressed(&self, c: &Command) -> bool {
        if c.disabled_reason.is_some() {
            return false;
        }
        let name = c.action.rsplit('/').next().unwrap_or_default();
        if name == "toggle.lock" {
            return !self.size_locked;
        }
        c.pressed
            || self
                .pressed_actions
                .iter()
                .any(|a| a == name || a == c.action)
    }
}
#[derive(Clone, Debug)]
pub(crate) struct RibbonState {
    pub focus: RibbonFocus,
    pub active_tab: usize,
    pub mode: RibbonMode,
    pub toggles: RibbonToggleState,
    lang: UiLang,
    pub(super) tabs: Vec<Tab>,
    pub(super) catalog: Catalog,
    pub(super) hits: Vec<(Rect, RibbonHit)>,
    pub(super) rows: usize,
    expanded: RibbonMode,
    last_esc_exit: Option<Instant>,
}
fn step(i: usize, n: usize, back: bool) -> usize {
    let n = n.max(1);
    if back { (i + n - 1) % n } else { (i + 1) % n }
}
impl RibbonState {
    pub fn new(
        lang: UiLang,
        mode: RibbonMode,
        editor: &dyn EditorShellContribution,
        caret: CaretContext,
        bundle: &WorkspaceActionBundle,
    ) -> Self {
        let tabs = ribbon_tabs(lang, editor, caret);
        let mut catalog = Catalog::new(bundle, editor.prose());
        catalog.include_tabs(&tabs);
        Self {
            focus: Inactive,
            active_tab: 1,
            mode,
            lang,
            toggles: Default::default(),
            tabs,
            catalog,
            hits: vec![],
            rows: 1,
            expanded: if mode == RibbonMode::Compact {
                mode
            } else {
                RibbonMode::Full
            },
            last_esc_exit: None,
        }
    }
    pub(crate) fn paths(&self, lang: UiLang) -> std::collections::HashMap<String, String> {
        super::all_commands::ribbon_paths(&self.tabs, lang)
    }
    pub fn refresh(
        &mut self,
        lang: UiLang,
        editor: &dyn EditorShellContribution,
        caret: CaretContext,
    ) {
        self.lang = lang;
        let key = self.tab().physical();
        self.tabs = ribbon_tabs(lang, editor, caret);
        self.catalog.include_tabs(&self.tabs);
        self.active_tab = self
            .tabs
            .iter()
            .position(|t| t.physical() == key)
            .unwrap_or(1);
        self.apply_availability();
        if matches!(self.focus, TabBody { item_idx } | Dropdown { item_idx, .. } if item_idx != COLLAPSE && item_idx >= self.tab().items().count())
        {
            self.focus = TabStrip;
        }
        self.hits.clear();
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active_tab]
    }
    pub fn focused(&self) -> bool {
        self.focus != Inactive
    }
    pub fn hit(&self, x: u16, y: u16) -> Option<RibbonHit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains((x, y).into()))
            .map(|(_, h)| *h)
    }
    fn select(&mut self, i: usize) {
        if i == 0 {
            self.focus = FileMenu { idx: 0 }
        } else {
            if self.active_tab != i {
                self.hits.clear();
            }
            self.active_tab = i;
            let item_idx = self.visible_items().next().map_or(0, |(i, _)| i);
            self.focus = TabBody { item_idx }
        }
    }
    pub(super) fn set_mode(&mut self, mode: RibbonMode) -> RibbonEvent {
        if matches!(mode, RibbonMode::Full | RibbonMode::Compact) {
            self.expanded = mode
        }
        self.mode = mode;
        self.focus = Inactive;
        RibbonEvent::Mode(mode)
    }
    fn escape(&mut self, now: Instant) -> RibbonEvent {
        self.focus =
            match self.focus {
                Inactive => {
                    return if self.last_esc_exit.take().is_some_and(|t| {
                        now.saturating_duration_since(t) <= Duration::from_millis(300)
                    }) {
                        RibbonEvent::Swallowed
                    } else {
                        RibbonEvent::Ignored
                    };
                }
                TabStrip => {
                    self.last_esc_exit = Some(now);
                    Inactive
                }
                TabBody { .. } => TabStrip,
                Dropdown { item_idx, .. } if item_idx != COLLAPSE => TabBody { item_idx },
                StyleGallery { .. } => TabBody {
                    item_idx: self.gallery(),
                },
                _ => TabBody { item_idx: 0 },
            };
        RibbonEvent::Consumed
    }
    pub(super) fn gallery(&self) -> usize {
        self.tab()
            .items()
            .position(|c| c.action.ends_with("/styles.gallery"))
            .unwrap_or(0)
    }
    pub(super) fn children(&self) -> Vec<Command> {
        let i = match self.focus {
            StyleGallery { .. } => self.gallery(),
            Dropdown { item_idx, .. } => item_idx,
            _ => return vec![],
        };
        self.tab()
            .items()
            .nth(i)
            .map_or_else(Vec::new, |c| submenu(c.action))
    }
    fn invoke(&mut self, addr: Option<ActionAddr>) -> RibbonEvent {
        let Some(addr) = addr else {
            return RibbonEvent::Consumed;
        };
        self.focus = Inactive;
        RibbonEvent::Invoke(addr)
    }
    fn choose(&mut self, hit: RibbonHit) -> RibbonEvent {
        match hit {
            RibbonHit::Entry => self.focus = TabStrip,
            RibbonHit::All => {
                self.focus = Inactive;
                return RibbonEvent::OpenSearchActions;
            }
            RibbonHit::Tab(i) => self.select(i),
            RibbonHit::Collapse => {
                self.focus = Dropdown {
                    item_idx: COLLAPSE,
                    sub_idx: 0,
                }
            }
            RibbonHit::Item(i) => {
                let Some(c) = self.tab().items().nth(i).cloned() else {
                    return RibbonEvent::Consumed;
                };
                self.focus = TabBody { item_idx: i };
                if c.disabled_reason.is_some() {
                    return RibbonEvent::Consumed;
                }
                match c.action {
                    "action://vibe.markdown.editor/styles.gallery" => {
                        self.focus = StyleGallery { idx: 0 }
                    }
                    "action://vibe.editor.shell/ribbon.mode" => {
                        return self.choose(RibbonHit::Collapse);
                    }
                    action if !submenu(action).is_empty() => {
                        self.focus = Dropdown {
                            item_idx: i,
                            sub_idx: 0,
                        }
                    }
                    action => return self.invoke(ActionAddr::parse(action).ok()),
                }
            }
            RibbonHit::Style(i) => {
                if self.toggles.in_code_injection {
                    return self.choose(RibbonHit::Item(self.gallery()));
                }
                self.focus = StyleGallery { idx: i };
                return self.choose(RibbonHit::Sub(i));
            }
            RibbonHit::Sub(i) => {
                if let Dropdown { item_idx, .. } = self.focus
                    && i < 4
                {
                    use MarginPreset::*;
                    let event = match self.tab().items().nth(item_idx).map(|c| c.action) {
                        Some("action://vibe.editor.shell/width.focus") => Some(
                            RibbonEvent::SetWidthPreset([Some(66), Some(78), Some(100), None][i]),
                        ),
                        Some("action://vibe.editor.shell/margins.menu") if i < 3 => {
                            Some(RibbonEvent::SetMarginPreset([Normal, Narrow, Wide][i]))
                        }
                        _ => None,
                    };
                    if let Some(event) = event {
                        self.focus = Inactive;
                        return event;
                    }
                }
                let addr = match self.focus {
                    FileMenu { .. } => self.tabs[0]
                        .items()
                        .nth(i)
                        .filter(|c| c.disabled_reason.is_none())
                        .and_then(|c| ActionAddr::parse(c.action).ok()),
                    Dropdown {
                        item_idx: COLLAPSE, ..
                    } => return self.set_mode(MODES[i]),
                    _ => self
                        .children()
                        .get(i)
                        .and_then(|c| ActionAddr::parse(c.action).ok()),
                };
                return self.invoke(addr);
            }
        }
        RibbonEvent::Consumed
    }
}
#[path = "ribbon_hints.rs"]
mod hints;

#[test]
fn layout_presets_emit_typed_events() {
    use super::ribbon_tests::state;
    let mut s = state();
    s.active_tab = s
        .tabs
        .iter()
        .position(|tab| tab.physical() == Some('L'))
        .unwrap();
    for (item, choice, event) in [
        (0, 0, RibbonEvent::SetWidthPreset(Some(66))),
        (0, 3, RibbonEvent::SetWidthPreset(None)),
        (2, 2, RibbonEvent::SetMarginPreset(MarginPreset::Wide)),
    ] {
        s.choose(RibbonHit::Item(item));
        assert_eq!(s.choose(RibbonHit::Sub(choice)), event);
    }
}

#[path = "ribbon_input.rs"]
mod input;

#[test]
fn review_tab_does_not_consume_popup_shortcut() {
    use ratatui_crossterm::crossterm::event::KeyEvent;
    let mut s = super::ribbon_tests::state();
    s.tabs.push(Tab {
        keytip: Some(super::contribution::KeyTip {
            physical: 'R',
            ru: 'К',
        }),
        label: "Review".into(),
        groups: super::ribbon_tabs::review_groups(UiLang::En, Default::default()),
    });
    let key = |mods| Event::Key(KeyEvent::new(K::Char('r'), mods));
    let now = Instant::now();
    s.focus = Inactive;
    assert_eq!(s.handle(&key(M::ALT | M::SHIFT), now), RibbonEvent::Ignored);
    assert_eq!(s.handle(&key(M::ALT), now), RibbonEvent::Consumed);
    assert_eq!(s.tab().physical(), Some('R'));
}

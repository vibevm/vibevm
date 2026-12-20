#![deny(unsafe_code)]
use super::{
    all_commands::{AllCommandsModal, Catalog},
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
    AllCommands,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RibbonEvent {
    Ignored,
    Consumed,
    Swallowed,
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
    pub size_locked: bool,
    pub active_lang: String,
    pub text_width: u16,
    pub clamped_width: Option<u16>,
    pub is_dirty: bool,
}
impl RibbonToggleState {
    pub(super) fn pressed(&self, c: &Command) -> bool {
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
    pub(super) all: AllCommandsModal,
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
        Self {
            focus: Inactive,
            active_tab: 1,
            mode,
            lang,
            toggles: Default::default(),
            tabs: ribbon_tabs(lang, editor, caret),
            catalog: Catalog::new(bundle, editor.prose()),
            all: AllCommandsModal::default(),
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
    pub fn refresh(
        &mut self,
        lang: UiLang,
        editor: &dyn EditorShellContribution,
        caret: CaretContext,
    ) {
        self.lang = lang;
        let key = self.tab().physical();
        self.tabs = ribbon_tabs(lang, editor, caret);
        self.active_tab = self
            .tabs
            .iter()
            .position(|t| t.physical() == key)
            .unwrap_or(1);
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
    fn gallery(&self) -> usize {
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
                self.all.open(&self.catalog, &self.tabs, self.lang);
                self.focus = AllCommands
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
                        Some("action://vibe.editor.shell/margins.menu") => Some(
                            RibbonEvent::SetMarginPreset([Normal, Narrow, Wide, Compact][i]),
                        ),
                        _ => None,
                    };
                    if let Some(event) = event {
                        self.focus = Inactive;
                        return event;
                    }
                }
                let addr = match self.focus {
                    AllCommands => self.all.click(i, &self.catalog),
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
    pub fn handle(&mut self, event: &Event, now: Instant) -> RibbonEvent {
        if let Event::Mouse(m) = event
            && m.kind == MouseEventKind::Down(MouseButton::Left)
        {
            if let Some(hit) = self.hit(m.column, m.row) {
                return self.choose(hit);
            }
            return if self.focused() {
                self.focus = Inactive;
                RibbonEvent::Consumed
            } else {
                RibbonEvent::Ignored
            };
        }
        let Event::Key(k) = event else {
            return RibbonEvent::Ignored;
        };
        if k.kind != KeyEventKind::Press {
            return if self.focused() {
                RibbonEvent::Consumed
            } else {
                RibbonEvent::Ignored
            };
        }
        if k.code == K::Esc {
            return self.escape(now);
        }
        self.last_esc_exit = None;
        let letter = match event_to_key(event).map(|key| key.code) {
            Some(vibe_actions::KeyCode::Char(c)) => Some(c.to_ascii_uppercase()),
            _ => None,
        };
        if matches!(
            (k.code, k.modifiers),
            (K::F(9), M::SHIFT) | (K::F(1), M::CONTROL)
        ) {
            return self.set_mode(
                if matches!(self.mode, RibbonMode::Full | RibbonMode::Compact) {
                    RibbonMode::Tabs
                } else {
                    self.expanded
                },
            );
        }
        if k.code == K::F(9) || (letter == Some('T') && k.modifiers == M::CONTROL) {
            return self.choose(if self.focused() {
                RibbonHit::All
            } else {
                RibbonHit::Entry
            });
        }
        if self.focus == AllCommands {
            let addr = self.all.key(k.code, &self.catalog);
            return self.invoke(addr);
        }
        let enter = matches!(k.code, K::Enter | K::Char(' '));
        let back = matches!(k.code, K::Left | K::Up | K::BackTab);
        let arrow = back || matches!(k.code, K::Right | K::Down | K::Tab);
        match self.focus {
            Inactive | TabStrip => {
                if self.focus == Inactive && k.modifiers != M::ALT {
                    return RibbonEvent::Ignored;
                }
                if letter.is_some()
                    && let Some(i) = self.tabs.iter().position(|t| t.physical() == letter)
                {
                    self.select(i)
                } else if self.focus == Inactive {
                    return RibbonEvent::Ignored;
                } else if enter || k.code == K::Down {
                    self.select(self.active_tab)
                } else if arrow {
                    self.hits.clear();
                    self.active_tab = step(self.active_tab, self.tabs.len(), back)
                }
            }
            TabBody { item_idx } => {
                let found = self
                    .tab()
                    .items()
                    .position(|c| Some(c.keytip.physical) == letter);
                if let Some(i) = found.or(enter.then_some(item_idx)) {
                    return self.choose(RibbonHit::Item(i));
                }
                if arrow {
                    self.focus = TabBody {
                        item_idx: self.navigate(item_idx, k.code, back),
                    }
                }
            }
            focus => {
                let mut commands = self.children();
                let idx = match focus {
                    FileMenu { idx } => {
                        commands = self.tabs[0].items().cloned().collect();
                        idx
                    }
                    StyleGallery { idx } => idx,
                    Dropdown { sub_idx, .. } => sub_idx,
                    _ => 0,
                };
                let mode = matches!(
                    focus,
                    Dropdown {
                        item_idx: COLLAPSE,
                        ..
                    }
                );
                let found = if mode {
                    "1234".chars().position(|c| Some(c) == letter)
                } else {
                    commands
                        .iter()
                        .position(|c| Some(c.keytip.physical) == letter)
                };
                if let Some(i) = found.or(enter.then_some(idx)) {
                    return self.choose(RibbonHit::Sub(i));
                }
                if arrow {
                    let idx = step(idx, if mode { 4 } else { commands.len() }, back);
                    self.focus = match focus {
                        FileMenu { .. } => FileMenu { idx },
                        StyleGallery { .. } => StyleGallery { idx },
                        Dropdown { item_idx, .. } => Dropdown {
                            item_idx,
                            sub_idx: idx,
                        },
                        _ => focus,
                    };
                }
            }
        }
        RibbonEvent::Consumed
    }
    fn visible_items(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        self.hits.iter().filter_map(|&(r, h)| match h {
            RibbonHit::Item(i) => Some((i, r)),
            _ => None,
        })
    }
    fn navigate(&self, i: usize, key: K, back: bool) -> usize {
        let mut starts = vec![];
        let mut n = 0;
        let visible: Vec<_> = self.visible_items().collect();
        for g in &self.tab().groups {
            if !g.commands.is_empty()
                && (visible.is_empty() || visible.iter().any(|&(j, _)| j == n))
            {
                starts.push(n);
            }
            n += g.commands.len();
        }
        if matches!(key, K::Tab | K::BackTab) && !starts.is_empty() {
            let group = starts.partition_point(|&j| j <= i).saturating_sub(1);
            return starts[step(group, starts.len(), back)];
        }
        let Some(&(_, r)) = visible.iter().find(|&&(j, _)| j == i) else {
            return visible.first().map_or_else(|| step(i, n, back), |p| p.0);
        };
        if matches!(key, K::Up | K::Down) {
            return visible
                .iter()
                .filter(|(_, p)| p.y != r.y)
                .min_by_key(|(_, p)| p.x.abs_diff(r.x))
                .map_or(i, |p| p.0);
        }
        let row: Vec<_> = visible
            .iter()
            .filter(|(_, p)| p.y == r.y)
            .map(|p| p.0)
            .collect();
        row[step(
            row.iter().position(|&j| j == i).unwrap_or(0),
            row.len(),
            back,
        )]
    }
    pub fn status_hint(&self, lang: UiLang, macos_option_no: bool, mono: bool) -> Option<String> {
        let tab = if matches!(self.focus, FileMenu { .. }) {
            &self.tabs[0]
        } else {
            self.tab()
        };
        let sep = if mono { "|" } else { "·" };
        let mut path = format!("F9 {}", tab.keytip?.letter(lang));
        let children = self.children();
        let item = match self.focus {
            Inactive => return None,
            TabStrip => {
                return Some(format!(
                    "{} {} {}: {path} {} Enter: {} {} Esc: {}",
                    tab.label,
                    sep,
                    tr(lang, "path", "путь"),
                    sep,
                    tr(lang, "open", "открыть"),
                    sep,
                    tr(lang, "editor", "в текст")
                ));
            }
            AllCommands => {
                let text = self.all.selected_status_hint(lang);
                return Some(if mono {
                    super::glyphs::ascii_chrome(&text)
                } else {
                    text
                });
            }
            FileMenu { idx } | TabBody { item_idx: idx } => tab.items().nth(idx)?,
            Dropdown {
                item_idx: COLLAPSE, ..
            } => return Some(tr(lang, "Ribbon mode", "Режим ленты").into()),
            Dropdown { item_idx, sub_idx } => {
                path.push_str(&format!(
                    " {}",
                    tab.items().nth(item_idx)?.keytip.letter(lang)
                ));
                children.get(sub_idx)?
            }
            StyleGallery { idx } => {
                path.push_str(&format!(
                    " {}",
                    tab.items().nth(self.gallery())?.keytip.letter(lang)
                ));
                children.get(idx)?
            }
        };
        if item.disabled_reason.is_some() {
            return item.disabled_reason.clone();
        }
        let entry = self.catalog.get(item.action)?;
        path.push_str(&format!(" {}", item.keytip.letter(lang)));
        let label = super::ribbon_tabs::short_label(lang, entry.addr.name())
            .unwrap_or_else(|| entry.label(lang));
        let mut text = format!("{label} · {}", entry.hint(lang, &path, macos_option_no));
        if matches!(self.focus, TabBody { .. }) {
            let arrows = if mono {
                tr(lang, "Arrows", "Стрелки")
            } else {
                "←→↑↓"
            };
            text.push_str(&format!(
                " · {arrows} Tab: {} · Esc: {}",
                tr(lang, "navigate", "по ленте"),
                tr(lang, "tabs", "к вкладкам")
            ));
        }
        Some(if mono {
            super::glyphs::ascii_chrome(&text)
        } else {
            text
        })
    }
}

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

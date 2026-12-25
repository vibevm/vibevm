//! Client-owned Ctrl+B Space overlay. Rebuild results from the current
//! shell snapshot; only activation emits an intent.
use super::launcher::{LaunchAction, Launcher};
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::ShellAction,
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use vibe_mux::protocol::WindowId;
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{ModalFrame, SearchGroup, SearchPanel},
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Windows,
    Desktops,
    Commands,
    Grids,
    Settings,
    Launch,
}
const SCOPES: [Scope; 7] = [
    Scope::All,
    Scope::Windows,
    Scope::Desktops,
    Scope::Commands,
    Scope::Grids,
    Scope::Settings,
    Scope::Launch,
];
impl Scope {
    fn name(self, l: UiLang) -> &'static str {
        match self {
            Self::All => l.tr("All", "Всё"),
            Self::Windows => l.tr("Windows", "Окна"),
            Self::Desktops => l.tr("Desktops", "Столы"),
            Self::Commands => l.tr("Commands", "Команды"),
            Self::Grids => l.tr("Grids", "Сетки"),
            Self::Settings => l.tr("Settings", "Настройки"),
            Self::Launch => l.tr("Launch", "Запуск"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Window(WindowId),
    Desktop(u8),
    Command(ShellAction),
    Grid(String),
    Setting(String),
    Launch(String, LaunchAction),
}
impl Intent {
    fn scope(&self) -> Scope {
        match self {
            Self::Window(_) => Scope::Windows,
            Self::Desktop(_) => Scope::Desktops,
            Self::Command(_) => Scope::Commands,
            Self::Grid(_) => Scope::Grids,
            Self::Setting(_) => Scope::Settings,
            Self::Launch(..) => Scope::Launch,
        }
    }
}

pub struct Item {
    pub name: String,
    pub preview: String,
    pub intent: Intent,
}
#[derive(Clone)]
pub(super) struct Hit {
    pub group: &'static str,
    pub label: String,
    pub preview: String,
    pub intent: Intent,
    pub pinned: bool,
}

#[derive(Default)]
pub struct Search {
    pub launcher: Launcher,
    scope: Scope,
    query: String,
    selected: usize,
    action: Option<usize>,
    hits: Vec<Hit>,
}
impl Search {
    pub fn set(&mut self, scope: Scope, query: &str, items: &[Item], l: UiLang) {
        self.scope = scope;
        self.query = query.into();
        self.selected = 0;
        self.refresh(items, l);
    }

    /// Also call after a cache publication, locale change or filter toggle.
    pub fn refresh(&mut self, items: &[Item], l: UiLang) {
        self.action = None;
        self.hits.clear();
        let needle = self.query.to_lowercase();
        let launch = self.scope == Scope::Launch;
        if launch {
            self.launcher
                .append(&mut self.hits, l, &needle, needle.is_empty());
        }
        for scope in &SCOPES[1..6] {
            let related =
                launch && !needle.is_empty() && matches!(scope, Scope::Windows | Scope::Grids);
            if !related && self.scope != Scope::All && self.scope != *scope {
                continue;
            }
            for item in items.iter().filter(|i| i.intent.scope() == *scope) {
                if item.name.to_lowercase().contains(&needle)
                    || item.preview.to_lowercase().contains(&needle)
                {
                    self.hits.push(Hit {
                        group: scope.name(l),
                        label: format!("  {}", item.name),
                        preview: format!("  {}\n\n{}", item.name, item.preview),
                        intent: item.intent.clone(),
                        pinned: false,
                    });
                }
            }
        }
        if self.scope == Scope::All {
            self.launcher.append(&mut self.hits, l, &needle, false);
        }
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }

    pub fn step(&mut self, delta: isize) {
        let (index, count) = match &mut self.action {
            Some(i) => (i, LaunchAction::choices(false).len()),
            None => (&mut self.selected, self.hits.len()),
        };
        *index = index
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1));
    }

    pub fn tab(&mut self) {
        if matches!(self.activate(), Some(Intent::Launch(..))) {
            self.action = self.action.is_none().then_some(0);
        }
    }

    pub fn activate(&self) -> Option<Intent> {
        let hit = self.hits.get(self.selected)?;
        if let (Some(i), Intent::Launch(key, _)) = (self.action, &hit.intent) {
            return Some(Intent::Launch(
                key.clone(),
                LaunchAction::choices(hit.pinned)[i],
            ));
        }
        Some(hit.intent.clone())
    }

    pub fn surface(&self, width: u16, height: u16, tier: UiTier, l: UiLang) -> LayerSurface {
        let w = if width < 100 {
            width
        } else {
            (width - 10).min(128)
        };
        let h = if height < 16 {
            height
        } else {
            (height - 4).min(40)
        };
        let mut cells = Buffer::empty(Rect::new(0, 0, w, h));
        let title = if self.scope == Scope::Launch {
            format!(
                " {}   F2 {}   Tab {} ",
                self.scope.name(l),
                self.launcher.toggle_label(l),
                l.tr("Actions", "Действия")
            )
        } else {
            l.tr(
                " Search Everywhere   Ctrl+B Space ",
                " Поиск везде   Ctrl+B Space ",
            )
            .into()
        };
        let inner = ModalFrame {
            tier,
            title: &title,
        }
        .render_inner(cells.area, &mut cells);
        self.paint(inner, &mut cells, tier, l);
        LayerSurface {
            id: 0x53454152,
            layer: CompositorLayer::Overlay,
            rect: Rect::new((width - w) / 2, (height - h) / 2, w, h),
            exclusive_zone: Default::default(),
            cells,
            opacity_dim: true,
        }
    }

    fn paint(&self, area: Rect, cells: &mut Buffer, tier: UiTier, l: UiLang) {
        let scopes = SCOPES.map(|s| s.name(l));
        let hit = self.hits.get(self.selected);
        let mut preview = hit.map_or_else(
            || l.tr("No matches", "Нет совпадений").into(),
            |h| h.preview.clone(),
        );
        if let (Some(i), Some(hit)) = (self.action, hit) {
            preview = format!("{}\n\n  {}", hit.label, l.tr("Actions", "Действия"));
            for (j, a) in LaunchAction::choices(hit.pinned).iter().enumerate() {
                preview.push_str(&format!(
                    "\n  {} {}",
                    if j == i { ">" } else { " " },
                    a.label(l)
                ));
            }
        }
        // Reserve a heading even when scrolling into the middle of a group.
        let capacity = usize::from(area.height.saturating_sub(2));
        let mut start = self.selected;
        let mut used = 2;
        while start > 0 {
            used += 1 + usize::from(self.hits[start].group != self.hits[start - 1].group);
            if used > capacity {
                break;
            }
            start -= 1;
        }
        let mut rows: Vec<(&str, Vec<&str>)> = Vec::new();
        let mut selected = None;
        for (i, h) in self.hits.iter().enumerate().skip(start).take(capacity) {
            if rows.last().is_none_or(|r| r.0 != h.group) {
                rows.push((h.group, vec![]));
            }
            let g = rows.len() - 1;
            if i == self.selected {
                selected = Some((g, rows[g].1.len()));
            }
            rows[g].1.push(&h.label);
        }
        let groups: Vec<_> = rows
            .iter()
            .map(|(title, items)| SearchGroup { title, items })
            .collect();
        SearchPanel {
            tier,
            scopes: &scopes,
            scope: self.scope as usize,
            query: &self.query,
            groups: &groups,
            selected,
            preview: &preview,
        }
        .render(area, cells);
        if self.action.is_none() && !self.query.is_empty() {
            highlight(cells, area, tier, &self.query.to_lowercase());
        }
    }
}

// Match rendered cells, not byte offsets: wide glyphs and clipped lines
// must not spill the accent into the list or frame.
fn highlight(b: &mut Buffer, a: Rect, tier: UiTier, needle: &str) {
    let style = UiTokens::for_tier(tier)
        .key_tip
        .add_modifier(ratatui_core::style::Modifier::BOLD);
    for y in a.y.saturating_add(2)..a.bottom() {
        let mut text = String::new();
        let mut columns = Vec::new();
        let mut next = 0;
        for x in a.x + a.width / 2..a.right() {
            if x < next {
                continue;
            }
            let raw = b[(x, y)].symbol();
            next = x.saturating_add(ratatui_core::text::Span::raw(raw).width() as u16);
            let symbol = raw.to_lowercase();
            columns.extend(std::iter::repeat_n(x, symbol.len()));
            text.push_str(&symbol);
        }
        for (i, _) in text.match_indices(needle) {
            for &x in &columns[i..i + needle.len()] {
                b[(x, y)].set_style(style);
            }
        }
    }
}

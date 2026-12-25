//! Ribbon geometry and input use the same command catalogue.
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::{KeyTip, ShellAction},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use vibe_mux::wm::{ExclusiveZones, Size, SizeClass};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{Ribbon, RibbonItem, RibbonMode, RibbonTarget},
};

pub struct RibbonView {
    pub surface: LayerSurface,
    pub hits: Vec<(Rect, ShellAction)>,
}

struct Entry(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
impl Entry {
    fn item(&self, l: UiLang) -> RibbonItem<'static> {
        RibbonItem {
            title: l.tr(self.0, self.1),
            icon: self.2,
            key_tip: self.3,
        }
    }
    fn key(&self) -> char {
        self.3.as_bytes()[0] as char
    }
}
const TABS: &[(Entry, &[Entry])] = &[
    (
        Entry("Windows", "Окна", "▣", "w", ""),
        &[
            Entry("New window", "Новое окно", "□", "n", "new-window"),
            Entry("All windows", "Все окна", "▦", "a", "expose"),
            Entry("Minimize", "Свернуть", "_", "m", "minimize"),
            Entry("Floating", "Плавающее", "◇", "f", "toggle-floating"),
            Entry("Close", "Закрыть", "×", "x", "close-window"),
        ],
    ),
    (
        Entry("Desktops", "Столы", "▦", "t", ""),
        &[
            Entry("All desktops", "Все столы", "▦", "a", "mission-control"),
            Entry("Grids", "Сетки", "▥", "g", "grid-picker"),
            Entry("Sessions", "Сессии", "≡", "s", "sessions"),
        ],
    ),
    (
        Entry("Settings", "Настройки", "⚙", "p", ""),
        &[
            Entry("All settings…", "Все настройки…", "⚙", "a", "settings"),
            Entry("Help", "Справка", "?", "h", "help"),
        ],
    ),
];

pub fn key_tips() -> Vec<KeyTip> {
    TABS.iter()
        .flat_map(|(tab, items)| {
            items.iter().map(move |item| KeyTip {
                tab: tab.key(),
                key: item.key(),
                action: item.4,
            })
        })
        .collect()
}

/// `prefix` follows the input router's Prefix table. A transient reveal
/// changes the painted height but never the user's pinned reservation.
pub fn ribbon(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    mode: RibbonMode,
    prefix: bool,
    tab: char,
) -> Option<RibbonView> {
    let auto = mode == RibbonMode::AutoHide;
    if area.is_empty() || (auto && !prefix) {
        return None;
    }
    let class = SizeClass::from_outer(Size {
        cols: area.width,
        rows: area.height,
    });
    let compact =
        matches!(class, SizeClass::Tiny | SizeClass::Compact) || mode == RibbonMode::Compact;
    let display = if compact {
        RibbonMode::Compact
    } else if prefix {
        RibbonMode::Expanded
    } else {
        mode
    };
    let rect = Rect {
        height: display.reserved_rows().min(area.height),
        ..area
    };
    let mut cells = Buffer::empty(rect);
    let active_tab = TABS.iter().position(|(t, _)| t.key() == tab).unwrap_or(0);
    let items = TABS[active_tab].1;
    let tabs: Vec<_> = TABS.iter().map(|(t, _)| t.item(lang)).collect();
    let commands: Vec<_> = items.iter().map(|t| t.item(lang)).collect();
    let widget = Ribbon {
        tier,
        mode: display,
        revealed: prefix,
        show_tips: prefix || compact,
        tabs: &tabs,
        active_tab,
        commands: &commands,
    };
    let field = if compact {
        " [Space] "
    } else {
        lang.tr(
            "  Search everywhere…   Space  ",
            "  Искать везде…   Пробел  ",
        )
    };
    let search = Line::styled(field, UiTokens::for_tier(tier).search);
    let width = rect.width.min(search.width() as u16);
    let mut hits: Vec<_> = widget
        .render_with_hits(
            Rect {
                width: rect.width - width,
                ..rect
            },
            &mut cells,
        )
        .into_iter()
        .map(|(target, r)| {
            let action = match target {
                RibbonTarget::Tab(i) => ShellAction::RibbonTab(TABS[i].0.key()),
                RibbonTarget::Command(i) => ShellAction::RibbonAction(items[i].4),
            };
            (r, action)
        })
        .collect();
    let trigger = Rect::new(rect.right() - width, rect.y, width, 1);
    search.render(trigger, &mut cells);
    hits.push((trigger, ShellAction::SearchEverywhere));
    let top = if auto {
        0
    } else if compact {
        1
    } else {
        mode.reserved_rows()
    };
    Some(RibbonView {
        surface: LayerSurface {
            id: 0x902,
            layer: if auto {
                CompositorLayer::Overlay
            } else {
                CompositorLayer::Top
            },
            rect,
            exclusive_zone: ExclusiveZones {
                top,
                ..Default::default()
            },
            cells,
            opacity_dim: false,
        },
        hits,
    })
}

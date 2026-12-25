#![deny(unsafe_code)]
//! Ribbon geometry and input use the same command catalogue.
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::{KeyTip, LeaderKey, ShellAction},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};
use vibe_mux::wm::{ExclusiveZones, Size, SizeClass};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::{mix_color, palette::*},
    widgets::RibbonMode,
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
    fn key(&self) -> char {
        self.3.chars().next().unwrap()
    }
    fn title(&self, l: UiLang) -> &'static str {
        l.tr(self.0, self.1)
    }
}
const TABS: &[(Entry, &[Entry])] = &[
    (
        Entry("Desktops", "Столы", "С", "D", ""),
        &[
            Entry("New desktop", "Новый стол", "▣", "C", "new-desktop"),
            Entry(
                "Window to desktop",
                "Окно — отдельным столом",
                "◨",
                "!",
                "break-pane",
            ),
            Entry("Desktop left", "Стол влево", "←", "←", "previous-desktop"),
            Entry("Desktop right", "Стол вправо", "→", "→", "next-desktop"),
            Entry("By number", "Стол по номеру", "#", "1–9", "select-desktop"),
            Entry("All desktops", "Все столы", "▦", "↑", "mission-control"),
            Entry("All windows", "Все окна", "▤", "↓", "expose"),
            Entry("Switcher", "Переключатель", "⇥", "Tab", "switcher"),
            Entry("Rename", "Переименовать", "✎", ",", "rename-desktop"),
            Entry("Move window", "Переместить окно", "⇄", "g", "move-window"),
            Entry("Close desktop…", "Закрыть стол…", "✕", "&", "close-desktop"),
        ],
    ),
    (
        Entry("Windows", "Окна", "О", "W", ""),
        &[
            Entry("New window", "Новое окно", "□", "n", "new-window"),
            Entry("All windows", "Все окна", "▦", "w", "expose"),
            Entry("Launch", "Запуск", "⊕", "a", "launch"),
            Entry("Minimize", "Свернуть", "−", "m", "minimize"),
            Entry("Floating", "Плавающее", "◱", "f", "toggle-floating"),
            Entry("Close", "Закрыть", "✕", "x", "close-window"),
        ],
    ),
    (
        Entry("Layout", "Раскладка", "Л", "L", ""),
        &[Entry("Grids", "Сетки", "▥", "g", "grid-picker")],
    ),
    (
        Entry("Copy", "Копирование", "К", "C", ""),
        &[Entry("Scroll [", "Прокрутка [", "▤", "c", "scroll")],
    ),
    (
        Entry("Sessions", "Сессии", "Е", "S", ""),
        &[Entry("Sessions", "Сессии", "≡", "s", "sessions")],
    ),
    (
        Entry("View", "Вид", "В", "V", ""),
        &[Entry("All windows", "Все окна", "▤", "a", "expose")],
    ),
    (
        Entry("Settings", "Настройки", "Н", "T", ""),
        &[
            Entry("Quick settings", "Быстрые настройки", "⚙", "a", "settings"),
            Entry("Help", "Справка", "?", "h", "help"),
        ],
    ),
];
pub(crate) fn tab_labels(lang: UiLang) -> impl Iterator<Item = (&'static str, &'static str)> {
    TABS.iter()
        .map(move |(tab, _)| (tab.title(lang), lang.tr(tab.3, tab.2)))
}

pub fn key_tips(lang: UiLang) -> Vec<KeyTip> {
    let mut tips = Vec::new();
    for ((_, items), (_, badge)) in TABS.iter().zip(tab_labels(lang)) {
        let tab = badge.chars().next().unwrap();
        for item in *items {
            tips.push(KeyTip {
                tab,
                key: item.key(),
                action: item.4,
            });
        }
    }
    tips
}

impl RibbonView {
    /// The ribbon uses a lighter scrim than modal dialogs. Retain the compact
    /// surface and its hit coordinates; dim the uncovered desktop in place.
    pub fn paint(&self, scene: &mut Buffer, tier: UiTier) {
        let s = &self.surface;
        for y in scene.area.y..scene.area.bottom() {
            for x in scene.area.x..scene.area.right() {
                let c = &mut scene[(x, y)];
                if s.rect.contains((x, y).into()) {
                    c.clone_from(&s.cells[(x, y)]);
                } else if s.opacity_dim && tier == UiTier::T3 {
                    c.fg = mix_color(c.fg, c.bg, 0.6);
                    c.bg = mix_color(c.bg, BG, 0.35);
                    if y == s.rect.bottom() {
                        c.set_symbol("▀").set_fg(CARD);
                        c.bg = mix_color(c.bg, BG, 0.2);
                    }
                }
            }
        }
    }
}

pub fn ribbon(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    mode: RibbonMode,
    prefix: bool,
    tab: char,
) -> Option<RibbonView> {
    ribbon_with_tooltip(area, tier, lang, mode, prefix, tab, LeaderKey::CtrlB, None)
}
pub fn shortcut_for(action: &str, leader: LeaderKey) -> Option<String> {
    shortcut_for_lang(action, leader, UiLang::En)
}
pub fn shortcut_for_lang(action: &str, leader: LeaderKey, lang: UiLang) -> Option<String> {
    let key = match action {
        "new-desktop" => "c",
        "new-window" => lang.tr("W n", "О n"),
        "break-pane" => "!",
        "previous-desktop" => "←",
        "next-desktop" => "→",
        "select-desktop" => "1–9",
        "mission-control" => "↑",
        "expose" => "↓",
        "switcher" => "Tab",
        "rename-desktop" => ",",
        "move-window" => "g",
        "close-desktop" => "&",
        "launch" => "a",
        "minimize" => "h",
        "toggle-floating" => "F",
        "close-window" => "x",
        "grid-picker" => "G",
        "scroll" => "[",
        "sessions" => "s",
        "settings" => lang.tr("T a", "Н"),
        "help" => "?",
        _ => return None,
    };
    Some(chord(leader, key))
}
pub(crate) fn chord(leader: LeaderKey, key: &str) -> String {
    format!(
        "{} {key}",
        match leader {
            LeaderKey::CtrlB => "Ctrl+B",
            LeaderKey::F12 => "F12",
        }
    )
}
pub(crate) fn command_action(id: &'static str, lang: UiLang) -> ShellAction {
    if id == "settings" {
        ShellAction::RibbonTab(if lang == UiLang::Ru { 'Н' } else { 'T' })
    } else {
        ShellAction::RibbonAction(id)
    }
}

pub(crate) fn commands(
    lang: UiLang,
    leader: LeaderKey,
) -> impl Iterator<Item = (&'static str, &'static str, String)> {
    let mut seen = std::collections::HashSet::new();
    TABS.iter()
        .flat_map(|(_, items)| items.iter())
        .filter(move |e| seen.insert(e.4))
        .map(move |e| {
            (
                e.4,
                e.title(lang),
                shortcut_for_lang(e.4, leader, lang).unwrap(),
            )
        })
}
#[allow(clippy::too_many_arguments)]
pub fn ribbon_with_tooltip(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    mode: RibbonMode,
    prefix: bool,
    tab: char,
    leader: LeaderKey,
    focused_action: Option<&str>,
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
    let top = if auto {
        0
    } else if compact {
        1
    } else {
        mode.reserved_rows()
    };
    let height = if compact {
        1
    } else if prefix {
        7
    } else {
        top
    };
    let rect = Rect {
        height: height.min(area.height),
        ..area
    };
    let mut cells = Buffer::empty(rect);
    let t = UiTokens::for_tier(tier);
    let style = |fg| {
        if tier == UiTier::T3 {
            Style::default().fg(fg).bg(CARD)
        } else {
            t.ribbon
        }
    };
    let badge = t.key_tip.add_modifier(Modifier::BOLD);
    cells.set_style(rect, style(TXT));
    let active = TABS
        .iter()
        .position(|(e, _)| {
            e.key().eq_ignore_ascii_case(&tab) || e.2 == tab.to_uppercase().to_string()
        })
        .unwrap_or(0);
    let items = TABS[active].1;
    let mut hits = vec![];
    let mut put = |x: u16, y: u16, line: Line, limit: u16, action: Option<ShellAction>| {
        if y >= rect.height || x >= limit {
            return;
        }
        let w = (limit - x).min(line.width() as u16);
        let r = Rect::new(rect.x + x, rect.y + y, w, 1);
        line.render(r, &mut cells);
        if let Some(a) = action {
            hits.push((r, a));
        }
    };
    let search = Line::from(vec![
        Span::styled(
            if compact {
                ""
            } else {
                lang.tr("⌕ Search everywhere ", "⌕ Поиск везде ")
            },
            style(DIM),
        ),
        Span::styled(" Space ", badge),
    ]);
    let end = rect.width.saturating_sub(search.width() as u16 + 3);
    put(
        end,
        0,
        search,
        rect.width,
        Some(ShellAction::SearchEverywhere),
    );
    let command = |e: &Entry| {
        Line::from(vec![
            Span::styled(e.2, style(ACC).add_modifier(Modifier::BOLD)),
            Span::styled(
                if compact {
                    String::new()
                } else {
                    format!(" {} ", e.title(lang))
                },
                style(TXT),
            ),
            Span::styled(format!(" {} ", e.3), badge),
        ])
    };
    let tooltip = focused_action.and_then(|action| {
        let entry = items.iter().find(|e| e.4 == action)?;
        Some(format!(
            "{} · {}",
            entry.title(lang),
            shortcut_for_lang(action, leader, lang)?
        ))
    });
    let mut x = 1;
    if !compact {
        let pinned = tooltip.as_deref().filter(|_| (3..7).contains(&rect.height));
        // If the commands fit on one row, leave all tab labels in place.
        let pinned = if let Some(text) = pinned
            && items.iter().map(|e| command(e).width() + 2).sum::<usize>() <= rect.width as usize
        {
            put(
                2,
                rect.height - 1,
                Line::styled(text, style(ACC)),
                rect.width,
                None,
            );
            None
        } else {
            pinned
        };
        let mut spare =
            end.saturating_sub(pinned.map_or(0, |text| Line::from(text).width() as u16 + 2));
        // Reserve the active title and every tab key before fitting inactive titles.
        spare = spare.saturating_sub(
            3 + 6 * TABS.len() as u16 + Line::from(TABS[active].0.title(lang)).width() as u16,
        );
        for (i, (e, _)) in TABS.iter().enumerate() {
            let name = if i == active {
                format!(" {} ", e.title(lang))
            } else if pinned.is_some() && Line::from(e.title(lang)).width() > spare as usize {
                String::new()
            } else {
                spare = spare.saturating_sub(Line::from(e.title(lang)).width() as u16);
                e.title(lang).to_owned()
            };
            let line = Line::from(vec![
                Span::styled(name, if i == active { badge } else { style(DIM) }),
                Span::raw(" "),
                Span::styled(format!(" {} ", lang.tr(e.3, e.2)), badge),
            ]);
            let w = line.width() as u16;
            put(
                x,
                0,
                line,
                end,
                Some(ShellAction::RibbonTab(
                    lang.tr(e.3, e.2).chars().next().unwrap(),
                )),
            );
            x += w + 2;
        }
        if let Some(text) = pinned {
            put(x, 0, Line::styled(text, style(ACC)), end, None);
        }
    }
    if rect.height >= 7 {
        let captions = [
            lang.tr("Create", "Создание"),
            lang.tr("Navigate", "Переход"),
            lang.tr("Overview", "Обзор"),
            lang.tr("Arrange", "Порядок"),
        ];
        let mut start = 0;
        x = 2;
        for (i, caption) in captions.iter().enumerate() {
            if start >= items.len() {
                break;
            }
            let stop = (start + if i == 0 { 2 } else { 3 }).min(items.len());
            let group = &items[start..stop];
            for (j, e) in group.iter().enumerate() {
                put(
                    x,
                    2 + j as u16,
                    command(e),
                    rect.width,
                    Some(ShellAction::RibbonAction(e.4)),
                );
            }
            put(x, 5, Line::styled(*caption, style(DIM)), rect.width, None);
            x += group
                .iter()
                .map(|e| e.title(lang).chars().count() as u16)
                .max()
                .unwrap()
                + 10;
            if x + 2 < rect.width {
                for y in 2..6 {
                    put(x - 3, y, Line::styled("│", style(FAINT)), rect.width, None);
                }
            }
            start = stop;
        }
        let pin = Line::styled(lang.tr("Pin ribbon  ◇", "Закрепить ленту  ◇"), style(DIM));
        let at = rect.width.saturating_sub(pin.width() as u16 + 4);
        put(
            2,
            6,
            Line::styled(
                tooltip.as_deref().unwrap_or(lang.tr(
                    "Letter — command · Tab — next tab · Esc — hide ribbon",
                    "Буква — команда · Tab — следующая вкладка · Esc — скрыть ленту",
                )),
                style(if tooltip.is_some() { ACC } else { DIM }),
            ),
            at,
            None,
        );
        put(
            at,
            6,
            pin,
            rect.width,
            Some(ShellAction::RibbonAction("pin-ribbon")),
        );
    } else if compact || rect.height > 1 {
        x = 1;
        let mut y = u16::from(!compact);
        let limit = if compact { end } else { rect.width };
        for e in items {
            let mut line = command(e);
            if line.width() > usize::from(limit.saturating_sub(x)) && y + 1 < rect.height {
                x = 1;
                y += 1;
            }
            let avail = usize::from(limit.saturating_sub(x));
            if line.width() > avail {
                let fixed = line.spans[0].width() + line.spans[2].width();
                if compact || avail < fixed + 3 {
                    continue;
                }
                let mut label = String::new();
                for c in e.title(lang).chars() {
                    label.push(c);
                    if unicode_width::UnicodeWidthStr::width(label.as_str()) > avail - fixed - 3 {
                        label.pop();
                        break;
                    }
                }
                line.spans[1].content = format!(" {label}… ").into();
            }
            let w = line.width() as u16;
            put(x, y, line, limit, Some(ShellAction::RibbonAction(e.4)));
            x += w + 2;
        }
    }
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
            opacity_dim: auto,
        },
        hits,
    })
}

#[test]
fn pinned_russian_commands_keep_full_badges() {
    let view = ribbon(
        Rect::new(0, 0, 120, 40),
        UiTier::T3,
        UiLang::Ru,
        RibbonMode::Expanded,
        false,
        'D',
    )
    .unwrap();
    let cells = &view.surface.cells;
    for e in TABS[0].1 {
        let (r, _) = view
            .hits
            .iter()
            .find(|(_, a)| matches!(a, ShellAction::RibbonAction(id) if *id == e.4))
            .unwrap();
        let text: String = (r.x..r.right()).map(|x| cells[(x, r.y)].symbol()).collect();
        assert!(text.ends_with(&format!(" {} ", e.3)), "{text:?}");
        if e.3 == "&" {
            assert_eq!(r.y + 1, view.surface.rect.height);
            assert!(text.ends_with("…  & "));
        }
    }
}

#[test]
fn launch_has_a_unique_windows_tip() {
    assert_eq!(TABS.len(), 7);
    for lang in [UiLang::En, UiLang::Ru] {
        let tips = key_tips(lang);
        let tab = tips.iter().find(|t| t.action == "new-window").unwrap().tab;
        let actions: Vec<_> = tips
            .iter()
            .filter(|t| t.tab == tab && t.key == 'a')
            .map(|t| t.action)
            .collect();
        assert_eq!(actions, ["launch"]);
    }
}

#[test]
fn shortcuts_cover_all_tabs() {
    for (_, items) in TABS {
        for e in *items {
            assert!(
                shortcut_for(e.4, LeaderKey::F12)
                    .unwrap()
                    .starts_with("F12 ")
            );
        }
    }
    assert_eq!(
        shortcut_for("settings", LeaderKey::CtrlB).as_deref(),
        Some("Ctrl+B T a")
    );
    assert_eq!(shortcut_for("missing", LeaderKey::CtrlB), None);
}

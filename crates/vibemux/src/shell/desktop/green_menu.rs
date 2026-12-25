//! Green-button popover (Ctrl+B >). Indices follow visual navigation order.
use super::slim_bar::{label, width};
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    shell::host::Display,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use vibe_tui_kit::{UiTier, theme::palette::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Full,
    Zoom,
    OwnDesktop,
    GridSlot,
    ToggleFloating,
    FixedSize,
    Minimize,
    MoveDesktop,
    MoveKeyboard,
    Close,
}
use Action::*;
const TILES: [(Action, &str, &str, &str); 9] = [
    (
        Left,
        "◧",
        "left half · neighbour moves right",
        "левая половина · соседнее окно займёт правую",
    ),
    (
        Right,
        "◨",
        "right half · neighbour moves left",
        "правая половина · соседнее окно займёт левую",
    ),
    (Top, "⬒", "top half", "верхняя половина"),
    (Bottom, "⬓", "bottom half", "нижняя половина"),
    (TopLeft, "◰", "top left", "слева вверху"),
    (TopRight, "◳", "top right", "справа вверху"),
    (BottomLeft, "◱", "bottom left", "слева внизу"),
    (BottomRight, "◲", "bottom right", "справа внизу"),
    (Full, "▣", "full desktop", "на весь стол"),
];
const ITEMS: [(Action, &str, &str, &str, &str); 9] = [
    (Zoom, "▣", "Fill desktop", "На весь стол", "Ctrl+B z"),
    (
        OwnDesktop,
        "⊞",
        "On separate desktop",
        "На отдельный стол",
        "Ctrl+B !",
    ),
    (GridSlot, "◳", "To grid slot…", "В слот сетки…", "Ctrl+B G"),
    (ToggleFloating, "◱", "Floating", "Плавающее", "Ctrl+B F"),
    (FixedSize, "◇", "Fixed size", "Фиксированный размер", ""),
    (
        Minimize,
        "−",
        "Minimize to Dock",
        "Свернуть в Dock",
        "Ctrl+B h",
    ),
    (MoveDesktop, "→", "To desktop", "На стол", "▸"),
    (
        MoveKeyboard,
        "✥",
        "Move with keyboard",
        "Двигать с клавиатуры",
        "",
    ),
    (Close, "✕", "Close…", "Закрыть…", "Ctrl+B x"),
];
pub fn action(index: usize) -> Option<Action> {
    TILES
        .get(index)
        .map(|t| t.0)
        .or_else(|| ITEMS.get(index.checked_sub(TILES.len())?).map(|i| i.0))
}

#[derive(Default)]
pub struct Target<'a> {
    pub title: &'a str,
    pub desktop: &'a str,
    pub number: usize,
    pub floating: bool,
    pub hovered: Option<usize>,
}

struct Card {
    d: Display,
    layer: LayerSurface,
    bg: Color,
}
impl Card {
    fn style(&self, fg: Color, bg: Color, bold: bool) -> Style {
        let mut s = if self.d.tier == UiTier::T3 {
            Style::default().fg(fg).bg(bg)
        } else if bg == SEL {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
        };
        if bold {
            s = s.add_modifier(Modifier::BOLD);
        }
        s
    }
    fn put(&mut self, x: u16, y: u16, text: &str, style: Style) {
        let r = self.layer.rect;
        if x >= r.width || y >= r.height {
            return;
        }
        let area = Rect::new(r.x + x, r.y + y, width(text).min(r.width - x), 1);
        label(&mut self.layer.cells, self.d.tier, area, text, style);
    }
    fn text(&mut self, x: u16, y: u16, text: &str, fg: Color, bold: bool) {
        self.put(x, y, text, self.style(fg, self.bg, bold));
    }
    fn new(d: Display, id: u64, rect: Rect, bg: Color) -> Self {
        let mut card = Self {
            d,
            bg,
            layer: LayerSurface {
                id,
                layer: CompositorLayer::Overlay,
                rect,
                cells: Buffer::empty(rect),
                exclusive_zone: Default::default(),
                opacity_dim: false,
            },
        };
        let base = card.style(TXT, bg, false);
        card.layer.cells.set_style(rect, base);
        card
    }
    fn finish(mut self) -> LayerSurface {
        let r = self.layer.rect;
        if r.width >= 2 && r.height >= 2 {
            let rail = "─".repeat((r.width - 2) as usize);
            self.text(0, 0, &format!("╭{rail}╮"), FAINT, false);
            self.text(0, r.height - 1, &format!("╰{rail}╯"), FAINT, false);
            for y in 1..r.height - 1 {
                self.text(0, y, "│", FAINT, false);
                self.text(r.width - 1, y, "│", FAINT, false);
            }
        }
        self.layer
    }
}

pub fn render(d: Display, selected: usize) -> LayerSurface {
    menu(d, selected, &Target::default())
}
fn bounds(d: Display) -> Rect {
    let (w, h) = (d.width.min(48), d.height.min(20));
    Rect::new((d.width - w).min(4), (d.height - h).min(2), w, h)
}
fn tile_row(h: u16) -> u16 {
    if h == 20 { 4 } else { 1 }
}
pub(crate) fn tile_at(d: Display, x: u16, y: u16) -> Option<usize> {
    let r = bounds(d);
    let col = x.checked_sub(r.x + 2)?;
    let index = usize::from(col / 4);
    (r.height >= 3
        && r.width >= 5
        && x < r.right() - 1
        && y == r.y + tile_row(r.height)
        && col % 4 < 3
        && index < TILES.len())
    .then_some(index)
}
fn menu(d: Display, selected: usize, target: &Target<'_>) -> LayerSurface {
    let rect = bounds(d);
    let (w, h) = (rect.width, rect.height);
    let mut c = Card::new(d, 15, rect, CARD);
    if h < 3 || w < 5 {
        return c.finish();
    }
    let l = d.lang;
    let full = h == 20;
    let start = if full {
        7
    } else if h >= 13 {
        3
    } else {
        2
    };
    if full {
        c.text(2, 1, l.tr("Window", "Окно"), DIM, false);
        let x = if l == vibe_tui_kit::UiLang::Ru { 7 } else { 9 };
        c.text(x, 1, target.title, TXT, true);
        let suffix = format!(
            "· {} {} {}",
            l.tr("desktop", "стол"),
            target.number,
            target.desktop
        );
        c.text(x + width(target.title).min(w) + 1, 1, &suffix, DIM, false);
        c.text(2, 3, l.tr("Arrange", "Разместить"), FAINT, true);
    }
    let hover = if selected < TILES.len() {
        Some(selected)
    } else {
        target.hovered
    };
    for (i, (_, glyph, en, ru)) in TILES.iter().enumerate() {
        let on = hover == Some(i);
        let style = if on {
            c.style(ACC, SEL, true)
        } else {
            c.style(TXT, CARD2, false)
        };
        c.put(2 + i as u16 * 4, tile_row(h), &format!(" {glyph} "), style);
        if full && on {
            c.text(2, 5, l.tr(en, ru), DIM, false);
        }
    }
    let mut y = start;
    let skip = if h < 12 && selected != TILES.len() {
        1
    } else {
        0
    };
    for (i, &(item, icon, en, ru, key)) in ITEMS.iter().enumerate().skip(skip) {
        if full && matches!(item, GridSlot | MoveDesktop) {
            // Separate the desktop actions from the placement group.
            c.text(2, y, &"─".repeat((w - 4) as usize), FAINT, false);
            y += 1;
        }
        let on = selected == TILES.len() + i;
        let bg = if on { SEL } else { CARD };
        if on {
            c.put(1, y, &" ".repeat((w - 2) as usize), c.style(TXT, bg, false));
        }
        c.put(3, y, icon, c.style(if on { ACC } else { DIM }, bg, on));
        let name = l.tr(en, ru);
        c.put(6, y, name, c.style(TXT, bg, on));
        if item == ToggleFloating {
            c.put(
                7 + width(name),
                y,
                if target.floating { "●" } else { "○" },
                c.style(DIM, bg, false),
            );
        }
        if w > width(key) + 10 {
            c.put(
                w - 3 - width(key),
                y,
                key,
                c.style(if on { ACC } else { FAINT }, bg, false),
            );
        }
        y += 1;
    }
    if full {
        c.text(
            2,
            h - 2,
            l.tr(
                "↑↓ Enter · Esc · same menu: Ctrl+B >",
                "↑↓ Enter · Esc · то же меню: Ctrl+B >",
            ),
            FAINT,
            false,
        );
    }
    c.finish()
}

pub fn layers(d: Display, selected: usize, target: Target<'_>) -> Vec<LayerSurface> {
    let mut layers = vec![menu(d, selected, &target)];
    if action(selected) == Some(OwnDesktop) && d.width >= 93 && d.height >= 21 {
        let mut c = Card::new(d, 16, Rect::new(53, 9, 40, 5), CARD2);
        let l = d.lang;
        c.text(
            2,
            1,
            l.tr(
                "Moves to a new desktop on the right",
                "Окно уедет на новый стол справа",
            ),
            TXT,
            false,
        );
        c.text(
            2,
            2,
            l.tr("and fills it. To return:", "и займёт его целиком. Вернуть:"),
            DIM,
            false,
        );
        c.text(
            2,
            3,
            &format!(
                "{} {}»",
                l.tr(
                    "same button → «Back to desktop",
                    "та же кнопка → «Вернуть на стол"
                ),
                target.number
            ),
            DIM,
            false,
        );
        layers.push(c.finish());
    }
    layers
}

pub(crate) fn desktops(
    d: Display,
    selected: usize,
    current: usize,
    names: &[&str],
) -> LayerSurface {
    let parent = bounds(d);
    let w = d.width.min(34);
    let h = d
        .height
        .min(u16::try_from(names.len() + 3).unwrap_or(u16::MAX));
    let x = (parent.right() + 1).min(d.width - w);
    let y = (parent.bottom().saturating_sub(5)).min(d.height - h);
    let mut card = Card::new(d, 17, Rect::new(x, y, w, h), CARD2);
    let rows = usize::from(h.saturating_sub(2));
    let first = selected.saturating_add(1).saturating_sub(rows);
    for i in first..(first + rows).min(names.len() + 1) {
        let row = (i - first + 1) as u16;
        let text = if let Some(name) = names.get(i) {
            format!(" {} {} {name}", if i == current { "✓" } else { " " }, i + 1)
        } else {
            d.lang.tr("   + New desktop", "   + Новый стол").to_owned()
        };
        let s = if i == selected {
            card.style(ACC, SEL, true)
        } else {
            card.style(TXT, CARD2, false)
        };
        card.put(1, row, &" ".repeat(usize::from(w.saturating_sub(2))), s);
        card.put(1, row, &text, s);
    }
    card.finish()
}

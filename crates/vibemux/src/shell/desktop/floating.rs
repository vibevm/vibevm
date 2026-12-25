#![deny(unsafe_code)]
//! Client-local drag feedback over the last composed scene.
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::Direction,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Widget,
};
use vibe_mux::wm::{self, floating::SnapZone};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::{mix_color, palette::*},
    widgets::{WindowFrame, WindowHits},
};

/// The host supplies the single overlay placement from the tiled projection.
pub fn floating_frame(
    cells: &mut Buffer,
    tier: UiTier,
    lang: UiLang,
    title: &str,
    active: bool,
) -> WindowHits {
    frame_with_size(cells, tier, lang, title, active, false)
}

pub(crate) fn frame_with_size(
    cells: &mut Buffer,
    tier: UiTier,
    lang: UiLang,
    title: &str,
    active: bool,
    moving: bool,
) -> WindowHits {
    let floating = lang.tr("◱ floating", "◱ плавает");
    let a = cells.area;
    let sized = moving.then(|| format!("{}×{} {floating}", a.width, a.height));
    let badge = sized
        .as_deref()
        .filter(|s| a.width > s.chars().count() as u16 + 11)
        .unwrap_or(floating);
    let hits = WindowFrame {
        tier,
        title,
        active,
        lock_badge: Some(badge),
    }
    .render_with_hits(cells.area, cells);
    let w = badge.chars().count() as u16 + 2;
    if tier == UiTier::T3 && a.width > w + 9 && a.height >= 2 {
        cells.set_style(
            Rect::new(a.right() - 1 - w, a.y, w, 1),
            Style::default().fg(TEAL).add_modifier(Modifier::BOLD),
        );
        cells[(a.right() - 1, a.bottom() - 1)].set_symbol("◢");
    }
    hits
}

/// Paint before floating overlays so the divider cannot cut through them.
pub fn drag_handle(scene: &Buffer, border: Rect, tier: UiTier) -> LayerSurface {
    let vertical = border.height > border.width;
    let a = scene.area;
    let (left, right) = if vertical {
        (
            border.x.saturating_sub(a.x),
            a.right().saturating_sub(border.x),
        )
    } else {
        (
            border.y.saturating_sub(a.y),
            a.bottom().saturating_sub(border.y),
        )
    };
    let arrow = if vertical { "↔" } else { "↕" };
    let mut style = UiTokens::for_tier(tier)
        .key_tip
        .add_modifier(Modifier::BOLD);
    if tier == UiTier::T3 {
        style = style.fg(BG).bg(TEAL);
    }
    let label = Line::styled(format!(" {arrow} {left}|{right} "), style);
    let rect = Rect::new(
        border.x,
        border.y,
        if vertical {
            1 + label.width() as u16
        } else {
            border.width
        },
        if vertical { border.height } else { 2 },
    )
    .intersection(a);
    let mut cells = Buffer::empty(rect);
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            let c = &mut cells[(x, y)];
            c.clone_from(&scene[(x, y)]);
            if (vertical && x == border.x) || (!vertical && y == border.y) {
                c.set_symbol(if vertical { "┃" } else { "━" });
                if tier == UiTier::T3 {
                    c.set_fg(TEAL);
                }
            }
        }
    }
    if rect.height > 1 && rect.width > 1 {
        label.render(
            Rect::new(rect.x + 1, rect.y + 1, rect.width - 1, 1),
            &mut cells,
        );
    }
    LayerSurface {
        id: 0x916,
        layer: CompositorLayer::Overlay,
        rect,
        exclusive_zone: Default::default(),
        cells,
        opacity_dim: false,
    }
}

/// A painted desktop can also be the background of another composition pass.
pub fn backdrop(mut cells: Buffer, tier: UiTier, dim: f32) -> LayerSurface {
    if tier == UiTier::T3 {
        for c in &mut cells.content {
            if c.bg == BG && c.fg == ACCD && c.symbol() == " " {
                c.fg = TXT;
            }
            c.fg = mix_color(c.fg, c.bg, dim);
        }
    }
    LayerSurface {
        id: 0x910,
        layer: CompositorLayer::Background,
        rect: cells.area,
        cells,
        exclusive_zone: Default::default(),
        opacity_dim: false,
    }
}

/// `windows` covers visible windows only. Copy the underlay because compositor
/// surfaces are opaque. Guides cross blank cells and frame lines, not terminal text.
pub fn snap_preview(
    scene: &Buffer,
    area: wm::Rect,
    windows: &[Rect],
    edge: Direction,
    tier: UiTier,
    lang: UiLang,
) -> LayerSurface {
    let zone = match edge {
        Direction::Right => SnapZone::Right,
        Direction::Left => SnapZone::Left,
        Direction::Up => SnapZone::Top,
        Direction::Down => SnapZone::Bottom,
    };
    snap_preview_zone(scene, area, windows, zone, tier, lang)
}
pub fn snap_preview_zone(
    scene: &Buffer,
    area: wm::Rect,
    windows: &[Rect],
    zone: SnapZone,
    tier: UiTier,
    lang: UiLang,
) -> LayerSurface {
    let title = match zone {
        SnapZone::Right => lang.tr("Right half", "Правая половина"),
        SnapZone::Left => lang.tr("Left half", "Левая половина"),
        SnapZone::Top => lang.tr("Top half", "Верхняя половина"),
        SnapZone::Bottom => lang.tr("Bottom half", "Нижняя половина"),
        SnapZone::Full => lang.tr("Full desktop", "Весь стол"),
        SnapZone::TopLeft => lang.tr("Top left", "Слева вверху"),
        SnapZone::TopRight => lang.tr("Top right", "Справа вверху"),
        SnapZone::BottomLeft => lang.tr("Bottom left", "Слева внизу"),
        SnapZone::BottomRight => lang.tr("Bottom right", "Справа внизу"),
    };
    let r = zone.preview(area);
    let rect = Rect::new(r.x, r.y, r.width, r.height).intersection(scene.area);
    let mut cells = Buffer::empty(rect);
    let t = UiTokens::for_tier(tier);
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            let cell = &mut cells[(x, y)];
            cell.clone_from(&scene[(x, y)]);
            let horizontal = y == rect.y || y + 1 == rect.bottom();
            let boundary = horizontal || x == rect.x || x + 1 == rect.right();
            if tier == UiTier::T3 {
                let bg = if cell.bg == Color::Reset { BG } else { cell.bg };
                let fg = if cell.fg == Color::Reset {
                    TXT
                } else {
                    cell.fg
                };
                cell.bg = mix_color(bg, ACCD, 0.28);
                cell.fg = mix_color(fg, cell.bg, 0.50);
            }
            if boundary {
                let window = windows.iter().rev().find(|w| w.contains((x, y).into()));
                if let Some(w) = window
                    && cell.symbol() != " "
                    && !((x == w.x || x + 1 == w.right() || y == w.y || y + 1 == w.bottom())
                        && matches!(cell.symbol(), "─" | "│" | "╭" | "╮" | "╰" | "╯"))
                {
                    continue;
                }
                cell.set_symbol(if x == rect.x || x + 1 == rect.right() {
                    "┆"
                } else {
                    "╌"
                });
                if tier == UiTier::T3 {
                    cell.set_fg(ACC);
                }
            }
        }
    }
    let hint = lang.tr("release to snap here", "отпустите — встанет сюда");
    let label = Line::styled(
        format!(" {title} · {hint} "),
        t.key_tip.add_modifier(Modifier::BOLD),
    );
    let w = rect.width.min(label.width() as u16);
    let x = rect.x + (rect.width - w) / 2;
    let slots = (rect.y..rect.bottom()).map(|y| Rect::new(x, y, w, 1));
    if let Some(slot) = slots
        .filter(|s| windows.iter().all(|win| !win.intersects(*s)))
        .min_by_key(|s| s.y.abs_diff(rect.bottom().saturating_sub(3)))
        .or_else(|| (!rect.is_empty()).then(|| Rect::new(x, rect.y + rect.height / 2, w, 1)))
    {
        label.render(slot, &mut cells);
    }
    LayerSurface {
        id: 0x915,
        layer: CompositorLayer::Overlay,
        rect,
        exclusive_zone: Default::default(),
        cells,
        opacity_dim: false,
    }
}

/// Window content is a raw terminal snapshot. Decorate once, after focus is
/// known, so inactive text fades but blank cells and chrome stay consistent.
pub struct Pane<'a> {
    pub title: &'a str,
    pub path: &'a str,
    pub badge: Option<(&'a str, Color)>,
    pub floating: bool,
    pub active: bool,
    pub content: &'a Buffer,
}
impl Pane<'_> {
    pub fn paint(&self, scene: &mut Buffer, r: Rect, tier: UiTier, lang: UiLang) {
        if r.width < 3 || r.height < 3 {
            return;
        }
        let mut b = Buffer::empty(r);
        let base = if tier == UiTier::T3 {
            Style::default().fg(TXT).bg(PANEL)
        } else {
            Style::default()
        };
        b.set_style(r, base);
        let badge = self.badge.map(|(s, _)| s);
        if self.floating {
            floating_frame(&mut b, tier, lang, self.title, self.active);
        } else {
            WindowFrame {
                tier,
                title: self.title,
                active: self.active,
                lock_badge: badge,
            }
            .render_with_hits(r, &mut b);
        }
        if tier == UiTier::T3 {
            for c in &mut b.content {
                c.modifier.remove(Modifier::BOLD);
            }
            for offset in [1, 3, 5, 7] {
                if offset + 1 < r.width {
                    b[(r.x + offset, r.y)].set_fg(TXT);
                }
            }
            let mut end = r.right() - 1;
            if let Some((s, color)) = self.badge.or_else(|| {
                self.floating
                    .then_some((lang.tr("◱ floating", "◱ плавает"), TEAL))
            }) {
                let w = Line::from(s).width() as u16 + 2;
                if r.width > w + 9 {
                    end -= w;
                    b.set_style(
                        Rect::new(end, r.y, w, 1),
                        base.fg(color).add_modifier(Modifier::BOLD),
                    );
                }
            }
            if r.width > 9 {
                let x = r.x + 8;
                let title = Line::styled(
                    format!("{} ", self.title),
                    if self.active {
                        base.fg(ACC).add_modifier(Modifier::BOLD)
                    } else {
                        base.fg(DIM)
                    },
                );
                let n = (title.width() as u16).min(end - x);
                title.render(Rect::new(x, r.y, n, 1), &mut b);
                if x + n < end {
                    b.set_stringn(
                        x + n,
                        r.y,
                        format!("{} ", self.path),
                        (end - x - n) as usize,
                        base.fg(if self.active { DIM } else { FAINT }),
                    );
                }
            }
        }
        let src = self.content;
        for y in 0..(r.height - 2).min(src.area.height) {
            for x in 0..r.width.saturating_sub(4).min(src.area.width) {
                let c = &mut b[(r.x + 2 + x, r.y + 1 + y)];
                let source = &src[(src.area.x + x, src.area.y + y)];
                if source.fg == Color::Reset && source.symbol() == " " {
                    continue;
                }
                c.clone_from(source);
                if !self.active && tier == UiTier::T3 {
                    // Two-stage quarter tint (5/8 × 2/5) avoids upward bias on
                    // half-channel ties in the default terminal foreground.
                    c.fg = mix_color(c.fg, mix_color(c.fg, c.bg, 0.625), 0.4);
                }
            }
        }
        let clip = scene.area.intersection(r);
        for y in clip.y..clip.bottom() {
            for x in clip.x..clip.right() {
                scene[(x, y)].clone_from(&b[(x, y)]);
            }
        }
    }
}

/// Mode chip sits between the prefix hint and the desktop switcher.
pub fn mode_chip(b: &mut Buffer, tier: UiTier, lang: UiLang, floating: bool) {
    let label = if floating {
        lang.tr("◱ Floating desktop", "◱ Плавающий стол")
    } else {
        lang.tr("◫ Tiled desktop", "◫ Плиточный стол")
    };
    if b.area.width >= 38 && b.area.height > 0 {
        let mut style = UiTokens::for_tier(tier)
            .slim_bar
            .add_modifier(Modifier::BOLD);
        if tier == UiTier::T3 {
            style = style.fg(TEAL).bg(BAR);
        }
        let x = b.area.x
            + if lang == UiLang::En && floating {
                18
            } else {
                20
            };
        b.set_stringn(x, b.area.y, label, 18, style);
    }
}

/// Desktop switcher data is supplied by the session, not by the renderer.
pub struct DesktopTab<'a> {
    pub name: &'a str,
    pub active: bool,
    pub activity: bool,
    pub bell: bool,
}
pub fn desktop_bar(
    b: &mut Buffer,
    tier: UiTier,
    lang: UiLang,
    floating: bool,
    tabs: &[DesktopTab],
    right: &str,
) {
    let a = b.area;
    if a.is_empty() {
        return;
    }
    let mut row = Buffer::empty(Rect::new(0, 0, a.width, 1));
    let style = |fg| {
        if tier == UiTier::T3 {
            Style::default().fg(fg).bg(BAR)
        } else {
            Style::default()
        }
    };
    let bold = |fg| style(fg).add_modifier(Modifier::BOLD);
    row.set_style(row.area, style(TXT));
    let compact = a.width < 80;
    let mut x = if compact { 3 } else { 38 };
    if a.width > 1 {
        row.set_string(1, 0, "≡", bold(ACC));
    }
    if !compact {
        row.set_string(3, 0, lang.tr("Ctrl+B Menu", "Ctrl+B — меню"), style(DIM));
        mode_chip(&mut row, tier, lang, floating);
    }
    let end = a.width.saturating_sub(Line::from(right).width() as u16 + 1);
    for (i, tab) in tabs.iter().enumerate() {
        let dot = if tab.active { "◉" } else { "○" };
        let title = if compact {
            format!("{dot}{}", i + 1)
        } else {
            format!("{} {}", i + 1, tab.name)
        };
        let n = Line::from(title.as_str()).width() as u16;
        if end.saturating_sub(x) < n + 4 {
            break;
        }
        if !compact {
            row.set_string(x, 0, dot, style(if tab.active { ACC } else { DIM }));
            x += 2;
        }
        row.set_string(x, 0, title, if tab.active { bold(TXT) } else { style(DIM) });
        x += n;
        if tab.activity || tab.bell {
            x += u16::from(!compact);
            let (mark, st) = if tab.bell {
                ("!", bold(RED))
            } else {
                ("●", if compact { bold(AMBER) } else { style(AMBER) })
            };
            row.set_string(x, 0, mark, st);
            x += 1;
        }
        x += if compact { 1 } else { 3 };
    }
    if !compact && x < end {
        row.set_string(x, 0, "+", style(DIM));
    }
    if end >= if compact { 3 } else { 38 } {
        row.set_string(end, 0, right, style(DIM));
    }
    for x in 0..a.width {
        b[(a.x + x, a.y)].clone_from(&row[(x, 0)]);
    }
}

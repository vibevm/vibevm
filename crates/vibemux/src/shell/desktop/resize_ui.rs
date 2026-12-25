//! Resize feedback reflects a completed projection, never changes its geometry.
use crate::compositor::{CompositorLayer, LayerSurface};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};
use vibe_mux::{
    protocol::{BusCommand, ClientId, WindowId},
    wm::{ProjectedTile, ProjectionSummary, Size, SizeClass},
};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::{mix_color, palette::*},
};

fn surface(id: u64, rect: Rect) -> LayerSurface {
    LayerSurface {
        id,
        rect,
        cells: Buffer::empty(rect),
        layer: CompositorLayer::Overlay,
        exclusive_zone: Default::default(),
        opacity_dim: false,
    }
}

pub fn stack_strip<'a>(
    tile: &ProjectedTile,
    tier: UiTier,
    _lang: UiLang,
    title: impl Fn(WindowId) -> &'a str,
) -> Option<LayerSurface> {
    let ProjectedTile::Stack {
        rect: r,
        tabs,
        active,
    } = tile
    else {
        return None;
    };
    if r.width < 3 || r.height < 3 || tabs.is_empty() {
        return None;
    }
    let rect = Rect::new(r.x + 1, r.y, r.width - 2, 1);
    let mut bar = surface(0x920, rect);
    let base = paint(tier, FAINT, PANEL);
    bar.cells.set_style(rect, base);
    bar.cells
        .set_string(rect.x, rect.y, "─".repeat(rect.width as usize), base);
    let mut x = rect.x;
    for (i, id) in tabs.iter().enumerate() {
        if x >= rect.right() {
            break;
        }
        if i > 0 {
            bar.cells[(x, r.y)].set_symbol("│");
            x += 1;
        }
        let style = if id == active {
            paint(tier, ACC, SEL).add_modifier(Modifier::BOLD)
        } else {
            paint(tier, DIM, PANEL)
        };
        let line = Line::styled(format!(" {} ", title(WindowId(*id))), style);
        let w = (line.width() as u16).min(rect.right() - x);
        line.render(Rect::new(x, r.y, w, 1), &mut bar.cells);
        x += w;
    }
    Some(bar)
}

fn paint(tier: UiTier, fg: Color, bg: Color) -> Style {
    if tier == UiTier::T3 {
        Style::default().fg(fg).bg(bg)
    } else {
        Style::default()
    }
}

pub fn stack_footer(tile: &ProjectedTile, tier: UiTier, lang: UiLang) -> Option<LayerSurface> {
    let ProjectedTile::Stack { rect: r, tabs, .. } = tile else {
        return None;
    };
    if r.width < 3 || r.height < 3 || tabs.is_empty() {
        return None;
    }
    let count = stacked(lang, tabs.len());
    let count = count
        .trim_end_matches(" stacked")
        .trim_end_matches(" в стопке");
    let line = Line::styled(
        format!(" {} · {count} ", lang.tr("Stack", "Стопка")),
        paint(tier, FAINT, PANEL),
    );
    let rect = Rect::new(
        r.x + 1,
        r.y + r.height - 2,
        (r.width - 2).min(line.width() as u16),
        1,
    );
    let mut footer = surface(0x924, rect);
    line.render(rect, &mut footer.cells);
    Some(footer)
}

pub fn tiny_strip(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    title: &str,
    hidden: usize,
) -> LayerSurface {
    let rect = Rect::new(
        area.x,
        area.bottom().saturating_sub(1),
        area.width,
        area.height.min(1),
    );
    let mut bar = surface(0x922, rect);
    bar.layer = CompositorLayer::Top;
    bar.exclusive_zone.bottom = rect.height;
    bar.cells.set_style(rect, paint(tier, TXT, BAR));
    let more = match lang {
        UiLang::En => format!("{hidden} more"),
        UiLang::Ru => format!("ещё {hidden}"),
    };
    let detail = format!(" · {}×{} · {more} ·  ", area.width, area.height);
    let n = area.width.saturating_sub(detail.chars().count() as u16 + 9);
    Line::from(vec![
        Span::styled(
            format!(" {}", fit_title(title, n, tier)),
            paint(tier, ACC, BAR).add_modifier(Modifier::BOLD),
        ),
        Span::styled(detail, paint(tier, DIM, BAR)),
        Span::styled(
            "Ctrl+B ↓",
            paint(tier, TEAL, BAR).add_modifier(Modifier::BOLD),
        ),
    ])
    .render(rect, &mut bar.cells);
    bar
}

pub fn tiny_desktop(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    title: &str,
    hidden: usize,
    content: &Buffer,
) -> Buffer {
    let mut b = Buffer::empty(area);
    b.set_style(area, paint(tier, TXT, PANEL));
    let bar = tiny_strip(area, tier, lang, title, hidden);
    for y in 0..area.height.saturating_sub(1).min(content.area.height) {
        for x in 0..area.width.min(content.area.width) {
            b[(area.x + x, area.y + y)]
                .clone_from(&content[(content.area.x + x, content.area.y + y)]);
        }
    }
    b.merge(&bar.cells);
    b
}

pub(super) fn owner_message(
    cols: u16,
    lang: UiLang,
    owner: &str,
    size: Size,
    readonly: bool,
) -> String {
    let label = lang.tr("Size set by", "Размер задаёт");
    let action = lang.tr("fit this terminal", "подстроить под этот терминал");
    let dim = format!("{}×{}", size.cols, size.rows);
    let full = format!(" ◐ {label} {owner} · {dim}");
    let key = if readonly { "" } else { " · Ctrl+B r" };
    let fits = |s: &String| Line::from(s.as_str()).width() <= usize::from(cols);
    if !readonly {
        let msg = format!("{full}{key} — {action} ");
        if fits(&msg) {
            return msg;
        }
    }
    [
        format!("{full}{key} "),
        format!("{owner} · {dim}{key}"),
        format!("{dim}{key}"),
        if readonly {
            dim.clone()
        } else {
            key.trim().to_owned()
        },
    ]
    .into_iter()
    .find(fits)
    .unwrap_or_else(|| if readonly { dim } else { "Ctrl+B r".into() })
}

pub fn owner_banner(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    owner: &str,
    size: Size,
) -> LayerSurface {
    let message = owner_message(area.width, lang, owner, size, false);
    let rect = Rect {
        height: area.height.min(1),
        ..area
    };
    let mut bar = surface(0x921, rect);
    bar.layer = CompositorLayer::Top;
    bar.exclusive_zone.top = rect.height;
    let bg = mix_color(BAR, AMBER, 0.12);
    bar.cells.set_style(rect, paint(tier, TXT, bg));
    let w = rect.width.min(super::slim_bar::width(&message));
    Line::styled(message, paint(tier, AMBER, bg).add_modifier(Modifier::BOLD)).render(
        Rect::new(rect.x + (rect.width - w) / 2, rect.y, w, rect.height),
        &mut bar.cells,
    );
    bar
}

pub fn shadow(b: &mut Buffer, r: Rect, tier: UiTier) {
    if tier != UiTier::T3 {
        return;
    }
    let mut shade = |x, y| {
        if b.area.contains((x, y).into()) {
            let c = &mut b[(x, y)];
            c.fg = mix_color(c.fg, BLACK, 0.38);
            c.bg = mix_color(c.bg, BLACK, 0.38);
        }
    };
    for y in r.y.saturating_add(1)..r.bottom() {
        shade(r.right(), y);
    }
    for x in r.x.saturating_add(1)..=r.right() {
        shade(x, r.bottom());
    }
}

pub fn second_client(
    b: &mut Buffer,
    tier: UiTier,
    lang: UiLang,
    owner: &str,
    possessive: &str,
    size: Size,
    desktop: &Buffer,
) {
    let a = b.area;
    let w = size.cols.min(a.width);
    let h = size.rows.saturating_add(1).min(a.height.saturating_sub(1));
    if w == 0 || h == 0 {
        return;
    }
    let r = Rect::new(
        a.x + (a.width - w) / 2,
        a.y + (a.height - h).div_ceil(2),
        w,
        h,
    );
    shadow(b, r, tier);
    for y in 0..h.min(desktop.area.height) {
        for x in 0..w.min(desktop.area.width) {
            b[(r.x + x, r.y + y)].clone_from(&desktop[(desktop.area.x + x, desktop.area.y + y)]);
        }
    }
    b.merge(&owner_banner(a, tier, lang, owner, size).cells);
    let y = r.bottom().saturating_add(1);
    if y < a.bottom() {
        let left = format!(
            " {} {possessive} · {}×{} ",
            lang.tr("Desktop of", "стол"),
            size.cols,
            size.rows
        );
        let right = format!(
            " {}: {}×{} ",
            lang.tr("this terminal", "этот терминал"),
            a.width,
            a.height
        );
        let style = paint(tier, FAINT, BG);
        let end = r.right().saturating_sub(right.chars().count() as u16 + 3);
        b.set_stringn(r.x, y, left, w as usize, style);
        if end >= r.x + w / 2 {
            b.set_string(end, y, right, style);
        }
    }
}

pub fn fit_terminal(client: ClientId, window: WindowId) -> BusCommand {
    BusCommand::RefreshClient { client, window }
}

fn stacked(lang: UiLang, count: usize) -> String {
    let suffix = match lang {
        UiLang::En if count == 1 => "window stacked",
        UiLang::En => "windows stacked",
        UiLang::Ru if (11..=14).contains(&(count % 100)) => "окон в стопке",
        UiLang::Ru => match count % 10 {
            1 => "окно в стопке",
            2..=4 => "окна в стопке",
            _ => "окон в стопке",
        },
    };
    format!("{count} {suffix}")
}

pub fn resize_hud(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    old: Size,
    summary: &ProjectionSummary,
) -> LayerSurface {
    let class = match summary.size_class {
        SizeClass::Compact => lang.tr("Compact", "Компактный"),
        SizeClass::Tiny => lang.tr("Tiny", "Крошечный"),
        SizeClass::Regular => lang.tr("Regular", "Обычный"),
        SizeClass::Wide => lang.tr("Wide", "Широкий"),
    };
    let mut lines = vec![format!(
        "{}×{} → {}×{} · {class}",
        old.cols, old.rows, area.width, area.height
    )];
    if summary.stacked_count > 0 {
        lines.push(
            stacked(lang, summary.stacked_count)
                + lang.tr(" — restored when wider", " — вернутся, когда станет шире"),
        );
    } else if summary.clamped_floating {
        lines.push(
            lang.tr(
                "floating window moved inside",
                "плавающее окно сдвинуто внутрь",
            )
            .to_owned(),
        );
    }
    let width = lines
        .iter()
        .map(|s| Line::from(s.as_str()).width() + 6)
        .max()
        .unwrap_or(0)
        .min(area.width.into()) as u16;
    let height = area.height.min(2 + lines.len() as u16);
    let rect = Rect::new(
        area.x + area.width / 2 - width / 2,
        area.y + ((area.height - height) / 2).saturating_sub(1),
        width,
        height,
    );
    let mut hud = surface(0x923, rect);
    let edge = paint(tier, mix_color(CARD2, ACC, 0.35), CARD2);
    hud.cells.set_style(
        rect,
        UiTokens::for_tier(tier).hud.patch(paint(tier, TXT, CARD2)),
    );
    if height < 2 || width < 2 {
        return hud;
    }
    for (y, l, r) in [(rect.y, "╭", "╮"), (rect.bottom() - 1, "╰", "╯")] {
        hud.cells.set_string(
            rect.x,
            y,
            format!("{l}{}{r}", "─".repeat(width as usize - 2)),
            edge,
        );
    }
    for (i, line) in lines.iter().take(height as usize - 2).enumerate() {
        let y = rect.y + 1 + i as u16;
        for x in [rect.x, rect.right() - 1] {
            hud.cells[(x, y)].set_symbol("│").set_style(edge);
        }
        let style = if i == 0 {
            paint(tier, TXT, CARD2).add_modifier(Modifier::BOLD)
        } else {
            paint(tier, DIM, CARD2)
        };
        let n = (width - 2).min(line.chars().count() as u16);
        Line::styled(line.as_str(), style)
            .render(Rect::new(rect.x + (width - n) / 2, y, n, 1), &mut hud.cells);
    }
    hud
}

/// A projected stack occupies only its own tile. Its selected terminal is
/// legible at full strength, but focus chrome stays on the independent pane.
pub fn paint_stack<'a>(
    scene: &mut Buffer,
    tile: &ProjectedTile,
    tier: UiTier,
    lang: UiLang,
    title: impl Fn(WindowId) -> &'a str,
    content: &Buffer,
) {
    let ProjectedTile::Stack { rect: r, .. } = tile else {
        return;
    };
    let Some(top) = stack_strip(tile, tier, lang, title) else {
        return;
    };
    let Some(footer) = stack_footer(tile, tier, lang) else {
        return;
    };
    let a = Rect::new(r.x, r.y, r.width, r.height);
    let clip = a.intersection(scene.area);
    for y in clip.y..clip.bottom() {
        for x in clip.x..clip.right() {
            let c = &mut scene[(x, y)];
            c.reset();
            c.set_style(paint(tier, TXT, PANEL));
            let side = x == a.x || x == a.right() - 1;
            if y == a.y || y == a.bottom() - 1 || side {
                let glyph = match (x == a.x, x == a.right() - 1, y == a.y, y == a.bottom() - 1) {
                    (true, _, true, _) => "╭",
                    (_, true, true, _) => "╮",
                    (true, _, _, true) => "╰",
                    (_, true, _, true) => "╯",
                    (_, _, true, _) | (_, _, _, true) => "─",
                    _ => "│",
                };
                c.set_symbol(glyph).set_style(paint(tier, FAINT, PANEL));
            } else if x - a.x >= 2
                && a.right() - x > 2
                && y - a.y - 1 < content.area.height
                && x - a.x - 2 < content.area.width
            {
                let src = &content[(
                    content.area.x + (x - a.x - 2),
                    content.area.y + (y - a.y - 1),
                )];
                if src.fg != Color::Reset || src.symbol() != " " {
                    c.clone_from(src);
                }
            }
            for layer in [&top, &footer] {
                if layer.rect.contains((x, y).into()) {
                    c.clone_from(&layer.cells[(x, y)]);
                }
            }
        }
    }
}

#[test]
fn owner_shortcuts_fit() {
    for cols in [120, 70, 48] {
        for readonly in [false, true] {
            let msg = owner_message(
                cols,
                UiLang::Ru,
                "workstation",
                Size {
                    cols: 120,
                    rows: 36,
                },
                readonly,
            );
            assert!(Line::from(msg.as_str()).width() <= usize::from(cols));
            assert_eq!(msg.contains("· Ctrl+B r"), !readonly);
            assert_eq!(msg.contains("подстроить"), !readonly && cols == 120);
            assert!(msg.contains("120×36"));
        }
    }
}

pub(crate) fn fit_title(title: &str, columns: u16, tier: UiTier) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    let n = usize::from(columns);
    if title.width() <= n {
        return title.to_owned();
    }
    let suffix = if tier == UiTier::T0 { "..." } else { "…" };
    if n < suffix.width() {
        return String::new();
    }
    let mut used = suffix.width();
    let prefix: String = title
        .chars()
        .take_while(|c| {
            used += c.width().unwrap_or(0);
            used <= n
        })
        .collect();
    prefix + suffix
}

#[test]
fn tiny_title_marks_truncation() {
    for (tier, expected) in [(UiTier::T3, "nvim src/m…"), (UiTier::T0, "nvim src...")] {
        let bar = tiny_strip(
            Rect::new(0, 0, 40, 11),
            tier,
            UiLang::Ru,
            "nvim src/main.rs",
            3,
        );
        let text: String = bar.cells.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(expected), "{text}");
    }
}

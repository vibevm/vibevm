//! Resize feedback reflects a completed projection, never changes its geometry.
use crate::compositor::{CompositorLayer, LayerSurface};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier, text::Line, widgets::Widget};
use vibe_mux::{
    protocol::{BusCommand, ClientId, WindowId},
    wm::{ProjectedTile, ProjectionSummary, Size, SizeClass},
};
use vibe_tui_kit::{UiLang, UiTier, UiTokens, widgets::HudToast};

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
    lang: UiLang,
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
    let rect = Rect::new(r.x + 1, r.y + 1, r.width - 2, 1);
    let t = UiTokens::for_tier(tier);
    let mut bar = surface(0x920, rect);
    bar.cells.set_style(rect, t.ribbon);
    let label = Line::styled(lang.tr(" Stack  ", " Стопка  "), t.slim_bar);
    let mut x = rect.x + rect.width.min(label.width() as u16);
    label.render(rect, &mut bar.cells);
    let width = ((rect.right() - x) as usize / tabs.len()) as u16;
    for id in tabs {
        let style = if id == active {
            t.selection
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            t.ribbon
        };
        Line::styled(format!(" {} ", title(WindowId(*id))), style)
            .render(Rect::new(x, rect.y, width, 1), &mut bar.cells);
        x += width;
    }
    Some(bar)
}

fn strip(id: u64, area: Rect, tier: UiTier, message: String) -> LayerSurface {
    let rect = Rect::new(
        area.x,
        area.bottom().saturating_sub(1),
        area.width,
        area.height.min(1),
    );
    let mut bar = surface(id, rect);
    bar.layer = CompositorLayer::Top;
    bar.exclusive_zone.bottom = rect.height;
    bar.cells.set_style(rect, UiTokens::for_tier(tier).ribbon);
    Line::from(message).centered().render(rect, &mut bar.cells);
    bar
}

pub fn tiny_strip(area: Rect, tier: UiTier, lang: UiLang, hidden: usize) -> LayerSurface {
    let more = match lang {
        UiLang::En => format!("{hidden} more"),
        UiLang::Ru => format!("ещё {hidden}"),
    };
    strip(
        0x922,
        area,
        tier,
        format!("{}×{} · {more} · Ctrl+B ↓", area.width, area.height),
    )
}

pub fn owner_banner(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    owner: &str,
    size: Size,
) -> LayerSurface {
    let label = lang.tr("Size set by", "Размер задаёт");
    let action = lang.tr("fit this terminal", "подстроить под этот терминал");
    let message = format!(
        "{label} {owner} · {}×{} · Ctrl+B r — {action}",
        size.cols, size.rows
    );
    strip(0x921, area, tier, message)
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
        lines.push(stacked(lang, summary.stacked_count));
    }
    if summary.clamped_floating {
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
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let mut hud = surface(0x923, rect);
    let style = UiTokens::for_tier(tier).hud;
    hud.cells.set_style(rect, style);
    let toast = HudToast {
        tier,
        message: &lines[0],
    };
    if lines.len() == 1 {
        toast.render(rect, &mut hud.cells);
    } else {
        // Expand the kit toast vertically, retaining its tier-specific frame.
        let mut frame = Buffer::empty(Rect::new(0, 0, width, 3));
        let padding = " ".repeat(width.saturating_sub(6) as usize);
        HudToast {
            tier,
            message: &padding,
        }
        .render(frame.area, &mut frame);
        for y in 0..height {
            let row = if y == 0 {
                0
            } else if y + 1 == height {
                2
            } else {
                1
            };
            for x in 0..width {
                hud.cells[(rect.x + x, rect.y + y)].clone_from(&frame[(x, row)]);
            }
        }
        for (i, line) in lines
            .iter()
            .take(height.saturating_sub(2) as usize)
            .enumerate()
        {
            let row = Rect::new(
                rect.x + 1,
                rect.y + 1 + i as u16,
                width.saturating_sub(2),
                1,
            );
            let s = if i == 0 {
                style.add_modifier(Modifier::BOLD)
            } else {
                style
            };
            Line::styled(line.as_str(), s)
                .centered()
                .render(row, &mut hud.cells);
        }
    }
    hud
}

#![deny(unsafe_code)]
use super::slim_bar::width;
use crate::{input::KeyCode as K, shell::host::Display};
use ratatui_core::{
    buffer::Buffer,
    style::{Modifier, Style},
};
use vibe_mux::{
    protocol::{ModelSnapshot, PaneId},
    wm::{
        self, FrameProjection, Rect as R,
        split::{Axis, SplitNode},
    },
};
use vibe_tui_kit::{
    UiTier,
    theme::{mix_color, palette::*},
};

// The server accepts nested custom layouts. Encode each sibling pair's
// proportion independently so nested splits retain their axis and order.
fn layout(tree: &SplitNode) -> String {
    fn node(tree: &SplitNode, w: u16, h: u16) -> String {
        let prefix = format!("{w}x{h},0,0");
        let SplitNode::Split {
            axis,
            first,
            second,
            ratio,
        } = tree
        else {
            return format!("{prefix},0");
        };
        let n = (ratio * 65534.).round().clamp(1., 65533.) as u16;
        let m = 65534 - n;
        match axis {
            Axis::Horizontal => format!("{prefix}{{{},{}}}", node(first, n, h), node(second, m, h)),
            Axis::Vertical => format!("{prefix}[{},{}]", node(first, w, n), node(second, w, m)),
        }
    }
    let body = node(tree, 1, 1);
    let sum = body
        .bytes()
        .fold(0u16, |a, b| a.rotate_right(1).wrapping_add(b.into()));
    format!("select-layout '{sum:04x},{body}'")
}
pub(crate) fn equalize(tree: &SplitNode) -> Option<(String, String)> {
    let mut next = tree.clone();
    next.equalize();
    (next != *tree).then(|| (layout(&next), layout(tree)))
}

// The server moves a divider, not necessarily the trailing edge of the pane.
// Absolute sizes work on either side and undo even a partially clamped step.
pub fn tiled_resize(
    desktop: &wm::DesktopIntention,
    area: wm::Rect,
    pane: PaneId,
    key: K,
) -> Option<(char, u32, u32)> {
    let wm::DesktopIntention::Tiled(tree) = desktop else {
        return None;
    };
    let (axis, delta) = match key {
        K::Left => ('x', -4),
        K::Right => ('x', 4),
        K::Up => ('y', -2),
        K::Down => ('y', 2),
        _ => return None,
    };
    let g = tree.geometry(
        wm::split::WideRect {
            x: area.x.into(),
            y: area.y.into(),
            width: area.width.into(),
            height: area.height.into(),
        },
        (1, 1),
    )?;
    let r = g.panes.iter().find(|t| t.0 == pane.0)?.1;
    let (old, full) = if axis == 'x' {
        (r.width, area.width)
    } else {
        (r.height, area.height)
    };
    let new = old.saturating_add_signed(delta).max(1);
    (old < u32::from(full) && old != new).then_some((axis, old, new))
}

fn style(d: Display, fg: ratatui_core::style::Color, bg: ratatui_core::style::Color) -> Style {
    if d.tier == UiTier::T3 {
        Style::default().fg(fg).bg(bg)
    } else {
        Style::default()
    }
}
fn strip(b: &mut Buffer, d: Display, title: &str, r: R) {
    let l = d.lang;
    let bold = |fg, bg| style(d, fg, bg).add_modifier(Modifier::BOLD);
    let badge = l.tr(" resize ", " размер ");
    let x = r.x.saturating_add(11).saturating_add(width(title));
    if x.saturating_add(width(badge) + 5) <= r.x + r.width && r.y < d.height {
        b.set_string(x, r.y, badge, bold(BG, ACC));
    }
    let y = d.height - 1;
    for x in 0..d.width {
        b[(x, y)].reset();
        b[(x, y)].set_style(style(d, DIM, SEL));
    }
    let mut x = b
        .set_stringn(1, y, l.tr(" Resize ", " Размер "), 8, bold(BG, ACC))
        .0;
    x = b.set_stringn(x + 1, y, title, 18, bold(TXT, SEL)).0;
    for (key, label) in [
        ("Shift+←→↑↓", l.tr("edge", "край")),
        ("←→↑↓", l.tr("move", "двигать")),
        ("=", l.tr("equalize", "поровну")),
        ("Enter", l.tr("done", "готово")),
        ("Esc", l.tr("undo all", "отменить всё")),
    ] {
        if x + 2 >= d.width {
            break;
        }
        x = b.set_stringn(x + 2, y, key, 20, bold(ACC, SEL)).0;
        if x + 1 >= d.width {
            break;
        }
        x = b.set_stringn(x + 1, y, label, 20, style(d, DIM, SEL)).0;
    }
}
fn edge(b: &mut Buffer, d: Display, old: R, r: R) {
    let horizontal = old.width != r.width;
    let (a, z, lo, hi) = if horizontal {
        let (a, z) = if old.x != r.x {
            (old.x, r.x)
        } else {
            (old.x + old.width - 1, r.x + r.width - 1)
        };
        (a, z, r.y + 1, r.y + r.height - 1)
    } else {
        let (a, z) = if old.y != r.y {
            (old.y, r.y)
        } else {
            (old.y + old.height - 1, r.y + r.height - 1)
        };
        (a, z, r.x + 1, r.x + r.width - 1)
    };
    let ink = style(d, ACC, mix_color(PANEL, ACC, 0.12)).add_modifier(Modifier::BOLD);
    let point = |u, v| if horizontal { (u, v) } else { (v, u) };
    for u in a.min(z)..=a.max(z) {
        for v in lo..hi {
            if let Some(cell) = b.cell_mut(point(u, v)) {
                if u == z {
                    cell.set_symbol(if horizontal { "┆" } else { "┄" })
                        .set_style(ink);
                } else if d.tier == UiTier::T3 {
                    cell.bg = mix_color(cell.bg, ACC, 0.12);
                    cell.fg = mix_color(cell.fg, cell.bg, 0.5);
                }
            }
        }
    }
    let arrow = match (horizontal, z < a) {
        (true, true) => "◂",
        (true, false) => "▸",
        (false, true) => "▴",
        _ => "▾",
    };
    let (x, y) = point(a.min(z) + 1, lo + (hi - lo) / 2);
    if x < d.width && y < d.height - 1 {
        b.set_string(x, y, format!("{arrow} {}", a.abs_diff(z)), ink);
    }
}
fn hud(b: &mut Buffer, d: Display, near: R, lines: [String; 2]) {
    let w = (lines.iter().map(|s| width(s)).max().unwrap() + 6).min(d.width);
    let x = (near.x + near.width / 2)
        .saturating_sub(w / 2)
        .min(d.width - w);
    let y = (near.y + near.height / 2)
        .saturating_sub(2)
        .min(d.height - 5);
    let frame = style(d, ACC, CARD2);
    for i in 0..4 {
        let (left, ch, right) = match i {
            0 => ("╭", "─", "╮"),
            3 => ("╰", "─", "╯"),
            _ => ("│", " ", "│"),
        };
        b.set_string(
            x,
            y + i,
            format!("{left}{}{right}", ch.repeat(w as usize - 2)),
            frame,
        );
    }
    for (i, s) in lines.into_iter().enumerate() {
        let n = width(&s).min(w - 2);
        let ink = if i == 0 {
            style(d, TXT, CARD2).add_modifier(Modifier::BOLD)
        } else {
            style(d, DIM, CARD2)
        };
        b.set_stringn(x + (w - n) / 2, y + 1 + i as u16, s, n as usize, ink);
    }
}

pub fn draw(
    b: &mut Buffer,
    d: Display,
    m: &ModelSnapshot,
    id: PaneId,
    p: &FrameProjection,
    initial: Option<&FrameProjection>,
) {
    if d.height < 6 || d.width < 12 {
        return;
    }
    let title = |id| {
        let pane = &m.panes[&PaneId(id)];
        if pane.title.is_empty() {
            m.windows[&pane.window].name.as_str()
        } else {
            pane.title.as_str()
        }
    };
    let Some(active) = p.tiles.iter().find(|t| t.ids().contains(&id.0)) else {
        return;
    };
    let r = active.rect();

    let before = |id| -> Option<R> {
        initial?
            .tiles
            .iter()
            .find(|t| t.ids().contains(&id))
            .map(|t| t.rect())
    };
    // The preview moves the edge, not the underlying window header.
    let old = before(id.0).unwrap_or(r);
    strip(b, d, title(id.0), old);
    if (r.width, r.height) == (old.width, old.height) || r.width < 3 || r.height < 3 {
        return;
    }
    edge(b, d, old, r);
    let Some((other, near)) = p
        .tiles
        .iter()
        .filter_map(|t| {
            let other = *t.ids().first()?;
            let n = t.rect();
            let prev = before(other)?;
            (other != id.0 && (prev.width != n.width || prev.height != n.height))
                .then_some((other, n))
        })
        .max_by_key(|(_, n)| u32::from(n.width) * u32::from(n.height))
    else {
        return;
    };
    let verb = if r.width > old.width || r.height > old.height {
        d.lang.tr("shrinks to", "сузится до")
    } else {
        d.lang.tr("grows to", "расширится до")
    };
    hud(
        b,
        d,
        near,
        [
            format!("{}×{} → {}×{}", old.width, old.height, r.width, r.height),
            format!("{} {verb} {}×{}", title(other), near.width, near.height),
        ],
    );
}

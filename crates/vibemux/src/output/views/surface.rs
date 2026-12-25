use super::*;
use crate::{
    compositor::{Compositor, LayerSurface, WindowSurface},
    shell::desktop::{chrome, floating},
};
use ratatui_core::style::{Color, Modifier};
use vibe_mux::{
    server::Surfaces,
    term::Color as Ink,
    wm::{ProjectedTile, WindowPlacement},
};
fn color(c: Ink) -> Color {
    match c {
        Ink::Default => Color::Reset,
        Ink::Indexed(i) => Color::Indexed(i),
        Ink::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}
pub(crate) fn panes(
    d: Display,
    m: &ModelSnapshot,
    w: &Window,
    surfaces: &Surfaces,
    p: &FrameProjection,
    compositor: &Compositor,
    layers: &[LayerSurface],
) -> Buffer {
    let mut buffers = vec![];
    for t in &p.tiles {
        let (id, floating) = match *t {
            ProjectedTile::Window { id, floating, .. } => (id, floating),
            ProjectedTile::Stack { active, .. } => (active, false),
        };
        let pid = PaneId(id);
        let active = pid == w.active_pane;
        let Some(grid) = surfaces.get(&pid) else {
            continue;
        };
        let pane = &m.panes[&pid];
        let r = t.rect();
        let area = Rect::new(0, 0, r.width, r.height);
        let mut b = Buffer::empty(area);
        let title = if pane.title.is_empty() {
            &w.name
        } else {
            &pane.title
        };
        let margin = if r.width > 4 && r.height > 3 {
            if floating {
                floating::floating_frame(&mut b, d.tier, d.lang, title, active);
            } else {
                chrome::Chrome {
                    active,
                    icon: "□",
                    title,
                    path: &pane.cwd.to_string_lossy(),
                    floating,
                    fixed: pane.fixed_size.is_some(),
                }
                .render(d.tier, d.lang, area, &mut b);
            }
            1
        } else {
            0
        };
        let height = (r.height - 2 * margin) as usize;
        let start = (grid.y + 1).saturating_sub(height);
        for (y, row) in grid.rows.iter().skip(start).take(height).enumerate() {
            for (x, c) in row
                .cells
                .iter()
                .take((r.width - 2 * margin) as usize)
                .enumerate()
            {
                let cell = &mut b[(x as u16 + margin, y as u16 + margin)];
                let s = c.style;
                cell.set_symbol(&c.text)
                    .set_fg(color(s.fg))
                    .set_bg(color(s.bg));
                for (yes, flag) in [
                    (s.bold, Modifier::BOLD),
                    (s.dim, Modifier::DIM),
                    (s.italic, Modifier::ITALIC),
                    (s.underline, Modifier::UNDERLINED),
                    (s.reverse, Modifier::REVERSED),
                    (s.strike, Modifier::CROSSED_OUT),
                ] {
                    if yes {
                        cell.modifier.insert(flag)
                    }
                }
            }
        }
        if active && grid.x < (r.width - 2 * margin) as usize && grid.y - start < height {
            b[(grid.x as u16 + margin, (grid.y - start) as u16 + margin)]
                .modifier
                .insert(Modifier::REVERSED);
        }
        buffers.push((
            WindowPlacement {
                id,
                rect: r,
                z_order: i32::from(floating),
                floating,
                minimized: false,
            },
            b,
            active,
        ));
    }
    let windows: Vec<_> = buffers
        .iter()
        .map(|(placement, cells, active)| WindowSurface {
            placement: *placement,
            cells,
            active: *active,
            size_owner: true,
            fixed_size: false,
        })
        .collect();
    compositor.compose(d.width, d.height, &windows, layers)
}

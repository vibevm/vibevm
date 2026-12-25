use super::*;
use crate::{
    compositor::{Compositor, LayerSurface, WindowSurface, blit_grid_at},
    shell::desktop::{chrome, floating},
};
use vibe_mux::{
    server::Surfaces,
    wm::{ProjectedTile, WindowPlacement},
};
#[allow(clippy::too_many_arguments)]
pub(crate) fn panes(
    d: Display,
    m: &ModelSnapshot,
    w: &Window,
    surfaces: &Surfaces,
    p: &FrameProjection,
    compositor: &Compositor,
    layers: &[LayerSurface],
    snap: Option<(Rect, i32)>,
    scroll_offset: usize,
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
        if matches!(t, ProjectedTile::Stack { .. }) {
            let mut full = Buffer::empty(Rect::new(r.x, r.y, r.width, r.height));
            let mut content = Buffer::empty(area);
            blit_grid_at(
                grid,
                0,
                active,
                &mut content,
                if active { scroll_offset } else { 0 },
            );
            crate::shell::desktop::resize_ui::paint_stack(
                &mut full,
                t,
                d.tier,
                d.lang,
                |id| &m.panes[&PaneId(id.0)].title,
                &content,
            );
            for y in 0..r.height {
                for x in 0..r.width {
                    b[(x, y)].clone_from(&full[(x + r.x, y + r.y)]);
                }
            }
        } else {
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
            blit_grid_at(
                grid,
                margin,
                active,
                &mut b,
                if active { scroll_offset } else { 0 },
            );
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
            fixed_size: m.panes[&PaneId(placement.id)].fixed_size.is_some(),
        })
        .collect();
    compositor.compose_with_snap(d.width, d.height, &windows, layers, snap)
}

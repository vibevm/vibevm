specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
pub(super) fn columns(w: u16) -> usize {
    ((usize::from(w) + 1) / 21).max(1)
}
pub(super) fn layout(
    w: &Worktrees,
    l: &mut Layout,
    p: WorktreePrefs,
    cache: &tui_store::dir_meta_cache::DirMetaCache,
) {
    let a = l.area;
    let cols = columns(a.width);
    let height = match a.height {
        0 => return,
        1..=2 => 1,
        3..=4 => a.height,
        _ => 5,
    };
    let visible = usize::from(a.height / height);
    let start = (w.cursor().unwrap_or(0) / cols + 1).saturating_sub(visible) * cols;
    l.order = (0..w.model.nodes.len()).collect();
    l.cluster_total_bytes = treemap::complete_cluster_bytes(w, &l.order, cache);
    let colors = accent::tokens(&w.model, &l.order, None, p);
    let width = (u32::from(a.width) + 1) / cols as u32;
    for (offset, (&id, &token)) in l
        .order
        .iter()
        .zip(&colors)
        .skip(start)
        .take(cols * visible)
        .enumerate()
    {
        let x = (offset % cols) as u32 * width;
        l.tiles.push(Tile {
            id,
            token,
            prefix: String::new(),
            rect: Rect::new(
                a.x + x as u16,
                a.y + (offset / cols) as u16 * height,
                (width.saturating_sub(1)).min(u32::from(a.width) - x) as u16,
                height,
            ),
        });
    }
}

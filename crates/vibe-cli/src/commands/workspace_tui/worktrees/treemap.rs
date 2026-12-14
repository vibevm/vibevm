specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use tui_store::dir_meta_cache::DirMetaCache;
/// Reconstruct only a changed branch. A refresh inside the same branch keeps its captured tokens.
pub(super) fn reveal(w: &mut Worktrees, p: WorktreePrefs) {
    let mut chain = Vec::new();
    let mut parent = w.cursor().and_then(|i| w.model.nodes[i].parent);
    while let Some(i) = parent {
        chain.push(i);
        parent = w.model.nodes[i].parent;
    }
    chain.reverse();
    if !p.family_mode {
        chain.clear();
    }
    let keep = w
        .zoom
        .iter()
        .zip(&chain)
        .take_while(|((key, _, _), id)| w.model.resolve(key) == Some(**id))
        .count();
    w.zoom.truncate(keep);
    for &i in &chain[keep..] {
        let siblings = w.model.nodes[i]
            .parent
            .map_or(&w.model.roots, |j| &w.model.nodes[j].children);
        if let Some(rank) = siblings.iter().position(|v| *v == i) {
            let token = accent::tokens(&w.model, siblings, w.zoom.last().map(|z| z.1), p)[rank];
            let key = w.model.nodes[i].key.clone();
            w.zoom.push((key.clone(), token, key));
        }
    }
}
pub(super) fn complete_cluster_bytes(
    w: &Worktrees,
    order: &[usize],
    cache: &DirMetaCache,
) -> Option<u64> {
    if order.is_empty() {
        return None;
    }
    let mut total = 0u128;
    for &i in order {
        total += u128::from(cache.peek(&w.model.nodes[i].key.path)?.disk_bytes?);
    }
    Some(total.min(u128::from(u64::MAX)) as u64)
}

pub(super) fn layout(w: &Worktrees, l: &mut Layout, p: WorktreePrefs, cache: &DirMetaCache) {
    let parent = w.zoom.last().and_then(|z| w.model.resolve(&z.0));
    l.order = if !p.family_mode {
        (0..w.model.nodes.len()).collect()
    } else {
        parent
            .map_or(&w.model.roots, |i| &w.model.nodes[i].children)
            .clone()
    };
    let colors = accent::tokens(&w.model, &l.order, w.zoom.last().map(|z| z.1), p);
    let bytes = |i: usize| {
        cache
            .peek(&w.model.nodes[i].key.path)
            .and_then(|m| m.disk_bytes)
    };
    l.cluster_total_bytes = complete_cluster_bytes(w, &l.order, cache);
    let disk = p.treemap_metric == TreemapMetric::DiskBytes;
    l.fallback = disk && l.order.iter().any(|&i| bytes(i).is_none());
    let cells = usize::from(l.area.width) * usize::from(l.area.height);
    l.page_size = (cells / 16).max(1);
    let pos = w
        .cursor()
        .and_then(|i| l.order.iter().position(|v| *v == i))
        .unwrap_or(0);
    let start = pos / l.page_size * l.page_size;
    let items = l
        .order
        .iter()
        .enumerate()
        .skip(start)
        .take(l.page_size)
        .map(|(rank, &i)| {
            (
                rank,
                if disk && !l.fallback {
                    bytes(i).unwrap_or(1)
                } else {
                    1 + w.model.nodes[i].live_descendant_count as u64
                },
            )
        })
        .collect::<Vec<_>>();
    for (rank, rect) in squarify::mosaic(l.area, &items) {
        l.tiles.push(Tile {
            id: l.order[rank],
            rect,
            token: colors[rank],
            prefix: String::new(),
        });
    }
}
pub(super) fn neighbor(l: &Layout, id: usize, dx: i64, dy: i64) -> Option<usize> {
    let center = |r: Rect| {
        (
            2 * i64::from(r.x) + i64::from(r.width),
            2 * i64::from(r.y) + i64::from(r.height),
        )
    };
    let (cx, cy) = center(l.tiles.iter().find(|t| t.id == id)?.rect);
    l.tiles
        .iter()
        .filter_map(|t| {
            let (x, y) = center(t.rect);
            let (x, y) = (x - cx, y - cy);
            (x * dx + y * dy > 0).then_some((x * x + y * y, t.id))
        })
        .min()
        .map(|v| v.1)
}

#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
pub(super) fn connector(ascii: bool, last: bool) -> &'static str {
    match (ascii, last) {
        (true, true) => "`-",
        (true, false) => "|-",
        (false, true) => "└─",
        (false, false) => "├─",
    }
}
pub(super) fn layout(w: &Worktrees, l: &mut Layout, p: WorktreePrefs, ascii: bool) {
    let m = &w.model;
    let roots = if p.family_mode {
        m.roots.clone()
    } else {
        (0..m.nodes.len()).collect()
    };
    let mut stack = Vec::new();
    let push = |s: &mut Vec<_>, set: &[usize], depth: usize, parent| {
        let ordered = w.sidebar.ordered(m, set);
        let set = &ordered;
        let colors = accent::tokens(m, set, parent, p);
        for (rank, (&id, t)) in set.iter().zip(colors).enumerate().rev() {
            s.push((id, t, depth, rank + 1 == set.len()));
        }
    };
    push(&mut stack, &roots, 0, None);
    let mut rows = Vec::new();
    while let Some((id, t, depth, last)) = stack.pop() {
        l.order.push(id);
        rows.push((id, t, depth, last));
        if p.family_mode && !w.collapsed.contains(&m.nodes[id].key) {
            push(&mut stack, &m.nodes[id].children, depth + 1, Some(t));
        }
    }
    let pos = w
        .cursor()
        .and_then(|i| l.order.iter().position(|v| *v == i))
        .unwrap_or(0);
    let start = (pos + 1).saturating_sub(usize::from(l.area.height));
    for (y, (id, token, d, last)) in rows
        .into_iter()
        .skip(start)
        .take(l.area.height.into())
        .enumerate()
    {
        let prefix = if d == 0 {
            String::new()
        } else {
            format!(
                "{}{}",
                "  ".repeat((d - 1).min(usize::from(l.area.width) / 4)),
                connector(ascii, last)
            )
        };
        l.tiles.push(Tile {
            id,
            token,
            prefix,
            rect: Rect::new(l.area.x, l.area.y + y as u16, l.area.width, 1),
        });
    }
}

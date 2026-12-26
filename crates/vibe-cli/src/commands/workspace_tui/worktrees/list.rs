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

pub(super) fn draw_row(
    w: &Worktrees,
    tile: &Tile,
    title_name: &str,
    current: bool,
    theme: &Theme,
    lang: crate::commands::tg_i18n::UiLang,
    buf: &mut Buffer,
) {
    use crate::commands::tree::tui::theme::{Role, Tier};
    use ratatui_core::style::Style;
    let r = tile.rect;
    let node = &w.model.nodes[tile.id];
    let active = current && !w.files_focus;
    let ascii = theme.tier() == Tier::T0;
    if current && !active {
        buf.set_style(r, theme.cursor_inactive());
    }
    let margin = if r.width >= 10 { 2 } else { 0 };
    if active && margin > 0 {
        buf.set_string(
            r.x,
            r.y,
            if ascii { ">" } else { "▎" },
            theme.role_fg_bold(Role::Rose),
        );
    }
    let dirty = w
        .preview_cache
        .as_ref()
        .filter(|c| c.key == node.key)
        .and_then(|c| c.report.as_ref())
        .map(|p| p.dirty_count > 0);
    let (word, role, provider, age) = w.sidebar.info(node, lang, theme);
    let origin = if node.detached {
        lang.tr("detached", "без ветки")
    } else if node.primary {
        lang.tr("primary", "основное")
    } else {
        ""
    };
    let detail = match dirty {
        Some(true) => lang.tr("! dirty", "! изм."),
        Some(false) => lang.tr("clean", "чисто"),
        None => "",
    };
    let title = format!("{}{title_name}", tile.prefix);
    let mut x = r.x + margin;
    let mark_style = signals::style(
        theme.role_fg(Role::Iris),
        w.sidebar.creating.contains(&node.key.path),
    );
    if provider != "—" && r.width >= 12 {
        buf.set_string(x, r.y, signals::glyph(provider), mark_style);
        x += 2;
    }
    let width = r.width - (x - r.x);
    let mut put = |text: &str, width: u16, style| {
        buf.set_stringn(x, r.y, text, usize::from(width.saturating_sub(2)), style);
        x += width;
    };
    let status = if provider == "browser" && width >= 68 {
        28
    } else if width >= 31 {
        16
    } else {
        0
    };
    let extra = if width >= 58 { 14 } else { 0 };
    let meta = if width >= 50 { 22 } else { 0 };
    if status > 0 {
        put(word, status, role);
    }
    if width < 10 {
        buf.set_stringn(r.x, r.y, title, r.width.into(), Style::new());
        return;
    }
    put(
        &title,
        width - status - meta - extra,
        if active {
            theme.role_fg_bold(Role::Text)
        } else {
            theme.role_fg(Role::Text)
        },
    );
    if meta > 0 {
        put(provider, 13, mark_style);
        put(&age, 9, theme.role_fg(Role::Subtext));
    }
    if extra > 0 {
        put(
            if detail.is_empty() { origin } else { detail },
            extra,
            if dirty == Some(true) {
                theme.status_warn()
            } else {
                theme.dim()
            },
        );
    }
}

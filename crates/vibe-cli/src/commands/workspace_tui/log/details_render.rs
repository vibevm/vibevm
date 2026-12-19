#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::style::{Modifier, Style};
impl LogScreenState {
    pub(super) fn draw_details(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang) -> usize {
        let focused = self.focus == Pane::Details;
        let inner = system::panel::Panel::paint(r, l.tr("Details", "Детали"), focused, t, b);
        if inner.is_empty() {
            return 0;
        }
        let Some(d) = self.details() else {
            if let Some(oid) = self.oid() {
                line(
                    inner,
                    0,
                    b,
                    t.dim(),
                    &render::caption(
                        &format!("{} · {}", short(oid), l.tr("Loading…", "Загрузка…")),
                        t,
                    ),
                );
            }
            return 0;
        };
        let mut rows: Vec<(Style, String)> = Vec::new();
        let w = inner.width;
        let mut wrap = |text: &str, style: Style| {
            rows.extend(
                system::wrap::wrap_text(&render::caption(text, t), w.into())
                    .into_iter()
                    .map(|line| (style, line)),
            );
        };
        wrap(
            &d.subject,
            t.panel_body(focused).add_modifier(Modifier::BOLD),
        );
        if !d.body.trim().is_empty() {
            wrap("", t.panel_body(focused));
            wrap(d.body.trim(), t.panel_body(focused));
        }
        wrap("", t.panel_body(focused));
        let author = ellipsize(&d.author_name, w.saturating_sub(19), t);
        let stamp = render::timestamp(d.author_timestamp, w >= 19);
        wrap(
            &render::caption(&format!("{author} · {stamp}"), t),
            t.panel_body(focused),
        );
        wrap(
            &format!("{}: {}", l.tr("Commit", "Коммит"), short(&d.oid)),
            t.panel_body(focused),
        );
        wrap(
            &format!(
                "{}: {}",
                l.tr("Parents", "Родители"),
                d.parents
                    .iter()
                    .map(|s| short(s))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            t.panel_body(focused),
        );
        if !d.contained_in_branches.is_empty() {
            wrap(
                &format!(
                    "{}: {}",
                    l.tr("In branches", "В ветках"),
                    d.contained_in_branches.join(", ")
                ),
                t.panel_body(focused),
            );
        }
        if !d.contained_in_tags.is_empty() {
            wrap(
                &format!(
                    "{}: {}",
                    l.tr("In tags", "В тегах"),
                    d.contained_in_tags.join(", ")
                ),
                t.panel_body(focused),
            );
        }
        wrap("", t.panel_body(focused));
        wrap(
            &format!(
                "{} ({})",
                l.tr("Changed files", "Изменённые файлы"),
                d.files.len()
            ),
            t.panel_body(focused),
        );
        let h = inner.height as usize;
        let total = rows.len() + d.files.len().max(1);
        let start = self.scroll.min(total.saturating_sub(h));
        for y in 0..h {
            let i = start + y;
            if let Some((style, text)) = rows.get(i) {
                line(inner, y as u16, b, *style, text);
            } else if let Some(file) = d.files.get(i - rows.len()) {
                let status = file.status.chars().next().unwrap_or('?');
                let style = match status {
                    'A' => t.success(),
                    'M' => t.warning(),
                    'D' => t.danger(),
                    _ => t.status_info(),
                };
                let path = file
                    .old_path
                    .as_ref()
                    .map(|old| format!("{old} -> {}", file.path))
                    .unwrap_or_else(|| file.path.clone());
                let (left, right) = render::split(inner, 2);
                let selected = focused && i - rows.len() == self.file;
                if selected {
                    system::cursor::paint_row_bg(
                        Rect::new(r.x + 1, inner.y + y as u16, r.width.saturating_sub(2), 1),
                        system::cursor::CursorState::Active,
                        t,
                        b,
                    );
                }
                line(
                    left,
                    y as u16,
                    b,
                    if selected { t.cursor_active() } else { style },
                    &status.to_string(),
                );
                line(
                    right,
                    y as u16,
                    b,
                    if self.focus == Pane::Details && i - rows.len() == self.file {
                        t.cursor_active()
                    } else {
                        t.panel_body(focused)
                    },
                    &ellipsize(&path, right.width, t),
                );
            }
        }
        if d.files.is_empty() {
            let used = rows.len().saturating_sub(start).min(h) as u16;
            system::empty::EmptyState::paint(
                Rect {
                    y: inner.y + used,
                    height: inner.height - used,
                    ..inner
                },
                l.tr("No changed files", "Нет изменений"),
                None,
                t,
                b,
            );
        }
        total
    }
}

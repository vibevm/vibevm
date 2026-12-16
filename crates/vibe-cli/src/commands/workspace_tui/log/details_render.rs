specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::{
    style::{Modifier, Style},
    text::Line,
};
impl LogScreenState {
    pub(super) fn draw_details(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang) -> usize {
        let inner = frame(r, b, t, l.tr("Details", "Детали"));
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
            for source in text.split('\n') {
                let mut part = String::new();
                let mut used = 0;
                for word in source.split_whitespace() {
                    if used > 0 && used + 1 + Line::raw(word).width() > usize::from(w) {
                        rows.push((style, std::mem::take(&mut part)));
                        used = 0;
                    }
                    if used > 0 {
                        part.push(' ');
                        used += 1;
                    }
                    for c in word.chars().filter(|c| !c.is_control()) {
                        let width = Line::raw(c.to_string()).width();
                        if used > 0 && used + width > usize::from(w) {
                            rows.push((style, std::mem::take(&mut part)));
                            used = 0;
                        }
                        part.push(c);
                        used += width;
                    }
                }
                rows.push((style, part));
            }
        };
        wrap(&d.subject, t.text().add_modifier(Modifier::BOLD));
        if !d.body.trim().is_empty() {
            wrap("", t.text());
            wrap(d.body.trim(), t.text());
        }
        wrap("", t.text());
        let author = ellipsize(&d.author_name, w.saturating_sub(19), t);
        let stamp = render::timestamp(d.author_timestamp, w >= 19);
        wrap(
            &render::caption(&format!("{author} · {stamp}"), t),
            t.text(),
        );
        wrap(
            &format!("{}: {}", l.tr("Commit", "Коммит"), short(&d.oid)),
            t.text(),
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
            t.text(),
        );
        wrap(
            &format!(
                "{}: {}",
                l.tr("In branches", "В ветках"),
                d.contained_in_branches.join(", ")
            ),
            t.text(),
        );
        if !d.contained_in_tags.is_empty() {
            wrap(
                &format!(
                    "{}: {}",
                    l.tr("In tags", "В тегах"),
                    d.contained_in_tags.join(", ")
                ),
                t.text(),
            );
        }
        wrap("", t.text());
        wrap(
            &format!(
                "{} ({})",
                l.tr("Changed files", "Изменённые файлы"),
                d.files.len()
            ),
            t.text(),
        );
        let h = inner.height as usize;
        let total = rows.len() + d.files.len();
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
                    _ => t.accent(),
                };
                let path = file
                    .old_path
                    .as_ref()
                    .map(|old| format!("{old} -> {}", file.path))
                    .unwrap_or_else(|| file.path.clone());
                let (left, right) = render::split(inner, 2);
                line(left, y as u16, b, style, &status.to_string());
                line(
                    right,
                    y as u16,
                    b,
                    if self.focus == Pane::Details && i - rows.len() == self.file {
                        t.selection()
                    } else {
                        t.text()
                    },
                    &ellipsize(&path, right.width, t),
                );
            }
        }
        total
    }
}

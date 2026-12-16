//! Pure projection of cached history. Only last-frame geometry changes here.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::{Role, Tier};
use LogLayoutMode::*;
use ratatui_core::{style::Style, text::Line};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogLayoutMode {
    ThreePane,
    TwoPane,
    TwoPaneBranchesTop,
    Stacked,
    OnePane,
}
impl LogLayoutMode {
    pub(crate) fn for_size(w: u16, h: u16, branches: bool) -> Self {
        match w {
            128.. => ThreePane,
            84.. if branches => TwoPaneBranchesTop,
            84.. => TwoPane,
            64.. if h >= 20 => Stacked,
            _ => OnePane,
        }
    }
}
pub(super) fn caption(s: &str, t: &Theme) -> String {
    if t.tier() == Tier::T0 {
        s.replace('·', "|").replace('…', "...")
    } else {
        s.to_owned()
    }
}
fn split(r: Rect, w: u16) -> (Rect, Rect) {
    let w = w.min(r.width);
    (
        Rect { width: w, ..r },
        Rect {
            x: r.x + w,
            width: r.width - w,
            ..r
        },
    )
}
fn stack(r: Rect) -> (Rect, Rect) {
    let h = (u32::from(r.height) * 65 / 100) as u16;
    (
        Rect { height: h, ..r },
        Rect {
            y: r.y + h,
            height: r.height - h,
            ..r
        },
    )
}
fn panes(r: Rect, g: Geometry, open: bool, focus: Pane) -> [Rect; 3] {
    let empty = Rect::default();
    let w = r.width;
    let branch_width = (w.saturating_mul(22) / 100).clamp(24, 34);
    match LogLayoutMode::for_size(w, g.height, open) {
        ThreePane => {
            let (tree, rest) = split(r, if open { branch_width } else { 0 });
            let (table, d) = split(
                rest,
                rest.width - (w.saturating_mul(30) / 100).clamp(34, 46),
            );
            [tree, table, d]
        }
        TwoPane => {
            let (table, d) = split(r, w * 62 / 100);
            [empty, table, d]
        }
        TwoPaneBranchesTop => {
            let (top, d) = if g.height >= 22 { stack(r) } else { (r, empty) };
            let (tree, table) = split(top, branch_width);
            [tree, table, d]
        }
        Stacked => {
            let (top, d) = stack(r);
            if open {
                [top, empty, d]
            } else {
                [empty, top, d]
            }
        }
        OnePane if open => [r, empty, empty],
        OnePane if focus == Pane::Details => [empty, empty, r],
        OnePane => [empty, r, empty],
    }
}
// Gregorian day arithmetic, anchored at March 1 to put leap days last.
fn date(ts: i64) -> String {
    let day = ts.div_euclid(86400) + 719468;
    let era = day.div_euclid(146097);
    let d = day.rem_euclid(146097);
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let ordinal = d - (365 * y + y / 4 - y / 100);
    let m = (5 * ordinal + 2) / 153;
    let day = ordinal - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = era * 400 + y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
impl LogScreenState {
    pub(crate) fn draw(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        let mut g = Geometry {
            width: r.width,
            height: r.height,
            ..Geometry::default()
        };
        if r.height < 3 || r.width == 0 {
            self.geometry.set(g);
            return;
        }
        let content = Rect {
            y: r.y + 1,
            height: r.height - 2,
            ..r
        };
        let open = self.open(r.width);
        let [tree, table, details] = panes(content, g, open, self.focus);
        if !tree.is_empty() {
            let rows = self.rows(l);
            draw_branch_tree(
                tree,
                b,
                t,
                l,
                l.tr("Branches", "Ветки"),
                &rows,
                rows.get(self.branch).map(|r| r.key.as_str()),
                self.focus == Pane::Branches,
            );
            let height = tree.height.saturating_sub(3);
            g.start = self
                .branch
                .saturating_sub(height.saturating_sub(1) as usize);
            g.rows = Rect::new(tree.x + 1, tree.y + 2, tree.width.saturating_sub(2), height);
        }
        if !table.is_empty() {
            g.table_height = table.height.saturating_sub(3) as usize;
            self.table(table, b, t, l, r.width >= 96);
        }
        if !details.is_empty() {
            g.details_height = details.height.saturating_sub(2) as usize;
            g.details_rows = self.draw_details(details, b, t, l);
        }
        self.geometry.set(g);
        let strip = self.strip(l);
        line(
            r,
            0,
            b,
            t.accent(),
            &ellipsize(&caption(&strip, t), r.width, t),
        );
        let bar = if let Some(o) = &self.overlay {
            o.draw(content, b, t, l);
            o.bar(l)
        } else if self.focus == Pane::Branches {
            l.tr(
                "Enter: filter/fold · b: hide · Tab: panes · F8: delete tag · F2: menu",
                "Enter: фильтр/свернуть · b: скрыть · Tab: панели · F8: удалить тег · F2: меню",
            )
        } else if self.focus == Pane::Details {
            l.tr(
                "F4: files · Tab: panes · F3: diff · F2: menu",
                "F4: файлы · Tab: панели · F3: изменения · F2: меню",
            )
        } else if r.width < 84 {
            l.tr(
                "b: branches | /: filter | Tab: panes | F2: menu",
                "b: ветки | /: фильтр | Tab: панели | F2: меню",
            )
        } else {
            l.tr("b: branches · f: family · /: filter · Ctrl+G: go to · t: tag · F2: menu · F3: diff · Ctrl+Z: undo","b: ветки · f: семья · /: фильтр · Ctrl+G: перейти · t: тег · F2: меню · F3: изменения · Ctrl+Z: отмена")
        };
        line(r, r.height - 1, b, t.status_bar(), &caption(bar, t));
    }
    fn strip(&self, l: UiLang) -> String {
        if let Some((en, ru)) = &self.notice {
            return l.tr(en, ru).to_owned();
        }
        let mut parts = vec![
            self.root
                .as_deref()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ];
        if !self.marks.is_empty() {
            parts.push(format!(
                "{} {}",
                self.marks.len(),
                l.tr("selected", "выбрано")
            ));
        }
        let f = &self.filter;
        if f.only_my_family {
            parts.push(l.tr("Family only", "Только семья").into());
        }
        for (name, value) in [
            (
                l.tr("Branch", "Ветка"),
                f.branches
                    .first()
                    .map(|s| s.splitn(3, '/').nth(2).unwrap_or(s)),
            ),
            (l.tr("Author", "Автор"), f.author.as_deref()),
            (l.tr("Text", "Текст"), f.grep.as_deref()),
            (l.tr("Path", "Путь"), f.paths.first().map(String::as_str)),
            (l.tr("Since", "С"), f.since.as_deref()),
            (l.tr("Until", "До"), f.until.as_deref()),
        ] {
            if let Some(value) = value {
                parts.push(format!("{name}: {value}"));
            }
        }
        parts.push(if self.streaming {
            l.tr("Streaming…", "Загрузка…").into()
        } else {
            format!(
                "{}: {} {}",
                l.tr("Loaded", "Загружено"),
                self.commits.len(),
                l.tr("commits", "коммитов")
            )
        });
        parts.join(" · ")
    }
    fn table(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang, author: bool) {
        let inner = frame(r, b, t, l.tr("Graph + Table", "Граф и коммиты"));
        if inner.is_empty() {
            return;
        }
        let height = inner.height.saturating_sub(1) as usize;
        let start = (self.cursor + 1).saturating_sub(height);
        let graph_width = self
            .graph_rows
            .iter()
            .skip(start)
            .take(height)
            .map(|g| g.cells.len() * 2)
            .max()
            .unwrap_or(2)
            .min(12) as u16;
        let (mark, rest) = split(inner, 1);
        let (graph, rest) = split(rest, graph_width);
        let aw = if author { 10 } else { 0 };
        let dw = if inner.width >= 38 { 11 } else { 0 };
        let (subject, rest) = split(rest, rest.width.saturating_sub(aw + dw + 8));
        let (author, rest) = split(rest, aw);
        let (when, hash) = split(rest, dw);
        for (area, label) in [
            (subject, l.tr("Subject", "Тема")),
            (author, l.tr("Author", "Автор")),
            (when, l.tr("Date", "Дата")),
            (hash, l.tr("Hash", "Хеш")),
        ] {
            line(area, 0, b, t.dim(), label);
        }
        for (i, c) in self.commits.iter().enumerate().skip(start).take(height) {
            let y = (i - start + 1) as u16;
            let style = if i == self.cursor {
                if self.focus == Pane::Table {
                    t.selection()
                } else {
                    t.row_selection()
                }
            } else {
                t.text()
            };
            line(
                mark,
                y,
                b,
                style,
                if self.marks.contains(&c.oid) {
                    "*"
                } else {
                    " "
                },
            );
            let g = &self.graph_rows[i];
            let text = g.render_text(t.tier() == Tier::T0);
            line(graph, y, b, t.text(), &text);
            for (j, cell) in g.cells.iter().enumerate().take(graph.width as usize / 2) {
                let role = match cell.lane_color {
                    0 => Role::Accent,
                    1 => Role::Foam,
                    2 => Role::Subtext,
                    3 => Role::Love,
                    4 => Role::Muted,
                    5 => Role::Text,
                    _ => Role::Border,
                };
                b[(graph.x + 2 * j as u16, graph.y + y)].set_fg(t.color(role));
            }
            let mut badges = String::new();
            if let Some(refs) = self.refs.as_ref().and_then(|refs| refs.by_oid.get(&c.oid)) {
                for r in refs {
                    let prefix = if r.kind == LogRefKind::Tag { "#" } else { "" };
                    badges.push_str(&format!("[{prefix}{}]", r.short_name));
                    if let Some(place) = &r.place_badge {
                        badges.push_str(&format!("[{place}]"));
                    }
                }
            }
            let label = if badges.is_empty() {
                c.subject.clone()
            } else {
                format!(
                    "{} {}",
                    ellipsize(&badges, subject.width.saturating_sub(9), t),
                    c.subject
                )
            };
            line(
                subject,
                y,
                b,
                style,
                &ellipsize(&label, subject.width.saturating_sub(1), t),
            );
            line(
                author,
                y,
                b,
                style,
                &ellipsize(&c.author_name, aw.saturating_sub(1), t),
            );
            line(when, y, b, style, &date(c.author_timestamp));
            line(hash, y, b, style, short(&c.oid));
        }
    }
    fn draw_details(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang) -> usize {
        let inner = frame(r, b, t, l.tr("Details", "Детали"));
        if inner.is_empty() {
            return 0;
        }
        let Some(d) = self.details() else {
            if let Some(oid) = self.oid() {
                line(inner, 0, b, t.dim(), short(oid));
            }
            return 0;
        };
        let mut rows: Vec<(Style, String)> = Vec::new();
        let mut wrap = |s: &str| {
            for source in s.lines() {
                let mut part = String::new();
                let mut width = 0;
                for c in source.chars().filter(|c| !c.is_control()) {
                    let w = Line::raw(c.to_string()).width();
                    if width + w > inner.width as usize {
                        rows.push((t.text(), std::mem::take(&mut part)));
                        width = 0;
                    }
                    part.push(c);
                    width += w;
                }
                rows.push((t.text(), part));
            }
        };
        wrap(short(&d.oid));
        wrap(&d.oid);
        wrap(&format!(
            "{}: {} <{}> {}",
            l.tr("Author", "Автор"),
            d.author_name,
            d.author_email,
            date(d.author_timestamp)
        ));
        if d.committer_name != d.author_name || d.committer_email != d.author_email {
            wrap(&format!(
                "{}: {} <{}>",
                l.tr("Committer", "Коммитер"),
                d.committer_name,
                d.committer_email
            ));
        }
        wrap(&format!(
            "{}: {}",
            l.tr("Parents", "Родители"),
            d.parents
                .iter()
                .map(|s| short(s))
                .collect::<Vec<_>>()
                .join(" ")
        ));
        wrap(&d.subject);
        wrap(&d.body);
        wrap(&format!(
            "{}: {}",
            l.tr("In branches", "В ветках"),
            d.contained_in_branches.join(", ")
        ));
        wrap(&format!(
            "{}: {}",
            l.tr("In tags", "В тегах"),
            d.contained_in_tags.join(", ")
        ));
        wrap(&format!(
            "{} ({})",
            l.tr("Changed files", "Изменённые файлы"),
            d.files.len()
        ));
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
                let (left, right) = split(inner, 2);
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
                    &ellipsize(&file.path, right.width, t),
                );
            }
        }
        total
    }
}

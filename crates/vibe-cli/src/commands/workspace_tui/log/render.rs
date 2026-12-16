//! Pure projection of cached history. Only last-frame geometry changes here.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::{Role, Tier};
use LogLayoutMode::*;
use ratatui_core::text::Line;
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
pub(super) fn split(r: Rect, w: u16) -> (Rect, Rect) {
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
            let (tree, rest) = split(r, if open { 22 } else { 0 });
            let (table, d) = split(rest, rest.width.saturating_sub(34));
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
pub(super) fn timestamp(ts: i64, full: bool) -> String {
    let day = ts.div_euclid(86400) + 719468;
    let era = day.div_euclid(146097);
    let d = day.rem_euclid(146097);
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let ordinal = d - (365 * y + y / 4 - y / 100);
    let m = (5 * ordinal + 2) / 153;
    let day = ordinal - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = era * 400 + y + i64::from(month <= 2);
    let date = format!("{year:04}-{month:02}-{day:02}");
    if full {
        let seconds = ts.rem_euclid(86400);
        format!("{date} {:02}:{:02}", seconds / 3600, seconds / 60 % 60)
    } else {
        date
    }
}
fn relative(now: i64, ts: i64, w: u16, l: UiLang) -> String {
    let age = now.saturating_sub(ts);
    let (n, unit) = match age {
        0..60 => return l.tr("just now", "только что").into(),
        60..3600 => (age / 60, l.tr("m", "м")),
        3600..86400 => (age / 3600, l.tr("h", "ч")),
        86400..604800 => (age / 86400, l.tr("d", "д")),
        _ => return timestamp(ts, w >= 16),
    };
    format!("{n} {unit} {}", l.tr("ago", "назад"))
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
        let extra = u16::from(self.rebase_state.is_some());
        if let Some(s) = &self.rebase_state {
            line(
                r,
                1,
                b,
                t.danger(),
                &caption(&rebase_modal::banner(s, l, false), t),
            );
        }
        let content = Rect {
            y: r.y + 1 + extra,
            height: r.height - 2 - extra,
            ..r
        };
        let open = self.open(r.width);
        let [tree, table, details] = panes(content, g, open, self.focus);
        if !tree.is_empty() {
            let rows = self.rows(l);
            draw_branch_tree_with_options(
                tree,
                b,
                t,
                l,
                l.tr("Branches", "Ветки"),
                &rows,
                rows.get(self.branch).map(|r| r.key.as_str()),
                self.focus == Pane::Branches,
                BranchTreeOptions {
                    show_header: false,
                    show_where: false,
                },
            );
            let height = tree.height.saturating_sub(2);
            g.start = self
                .branch
                .saturating_sub(height.saturating_sub(1) as usize);
            g.rows = Rect::new(tree.x + 1, tree.y + 1, tree.width.saturating_sub(2), height);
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
            o.draw(content, b, t, l, self);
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
        let location = if let Some(refs) = &self.refs {
            let branch = refs
                .head_branch
                .as_deref()
                .unwrap_or(l.tr("detached", "отсоединено"));
            let place = refs
                .head_oid
                .as_ref()
                .and_then(|oid| refs.by_oid.get(oid))
                .and_then(|rs| rs.iter().find(|r| r.kind == LogRefKind::Head))
                .and_then(|r| r.place_badge.as_ref());
            place.map_or_else(|| branch.to_owned(), |p| format!("{p} : {branch}"))
        } else {
            self.root
                .as_deref()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let n = self.commits.len();
        let count = if self.streaming {
            format!("{n} · {}", l.tr("loading", "загрузка"))
        } else {
            let ru = match (n % 100, n % 10) {
                (11..=14, _) => "коммитов",
                (_, 1) => "коммит",
                (_, 2..=4) => "коммита",
                _ => "коммитов",
            };
            format!(
                "{n} {}",
                l.tr(if n == 1 { "commit" } else { "commits" }, ru)
            )
        };
        let mut parts = vec![location, count];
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
        parts.join(" · ")
    }
    fn badges(&self, oid: &str, width: u16, t: &Theme) -> String {
        let budget = width.saturating_sub(24);
        let Some(snapshot) = &self.refs else {
            return String::new();
        };
        let Some(refs) = snapshot.by_oid.get(oid) else {
            return String::new();
        };
        let head = refs.iter().find(|r| r.kind == LogRefKind::Head);
        let attached = snapshot.head_branch.is_some()
            || head.is_some_and(|h| {
                h.place_badge.is_some()
                    && refs.iter().any(|r| {
                        r.kind == LogRefKind::LocalBranch && r.place_badge == h.place_badge
                    })
            });
        let mut labels = Vec::new();
        for r in refs {
            let name = &r.short_name;
            let label = match r.kind {
                LogRefKind::Head if attached => continue,
                LogRefKind::Head => "HEAD".into(),
                LogRefKind::Tag if t.tier() == Tier::T0 => format!("#{name}"),
                LogRefKind::Tag => format!("◇ {name}"),
                _ => {
                    let place = r.place_badge.as_ref().or_else(|| {
                        head.filter(|_| {
                            r.kind == LogRefKind::LocalBranch
                                && snapshot.head_branch.as_ref() == Some(name)
                        })
                        .and_then(|h| h.place_badge.as_ref())
                    });
                    place.map_or_else(|| name.clone(), |p| format!("{name} {p}"))
                }
            };
            labels.push(label);
        }
        for count in (0..=labels.len().min(2)).rev() {
            let more = labels.len() - count;
            let suffix = if more == 0 {
                String::new()
            } else {
                format!("+{more} ")
            };
            let mut out = String::new();
            for name in &labels[..count] {
                out.push_str(&format!("[{name}] "));
            }
            if count == 1
                && Line::raw(&out).width() <= budget as usize
                && Line::raw(&out).width() + suffix.len() > budget as usize
            {
                return out;
            }
            out.push_str(&suffix);
            if Line::raw(&out).width() <= budget as usize {
                return out;
            }
            if count == 1 && budget as usize >= suffix.len() + 7 {
                return format!(
                    "[{}] {suffix}",
                    ellipsize(&labels[0], budget - suffix.len() as u16 - 3, t)
                );
            }
        }
        String::new()
    }
    fn table(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang, author: bool) {
        let inner = frame(r, b, t, l.tr("Commits", "Коммиты"));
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
            .map(|g| g.cells.len() + 1)
            .max()
            .unwrap_or(2)
            .min(14) as u16;
        let (mark, rest) = split(inner, 1);
        let aw = match inner.width {
            66.. => 16,
            54.. => 12,
            _ if author => 10,
            _ => 0,
        };
        let dw = match inner.width {
            85.. => 16,
            38.. => 11,
            _ => 0,
        };
        // Leave room for a 16-cell branch badge, 24 subject cells and an ellipsis.
        let available = rest.width.saturating_sub(aw + dw + 8);
        let graph_width = if inner.width >= 82 {
            graph_width.min(available.saturating_sub(41).max(2))
        } else {
            graph_width
        };
        let (graph, rest) = split(rest, graph_width);
        let (subject, rest) = split(rest, available.saturating_sub(graph_width));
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
            let ascii = t.tier() == Tier::T0;
            for (j, cell) in g.cells.iter().enumerate().take(graph.width as usize) {
                let role = match cell.lane_color {
                    0 => Role::Accent,
                    1 => Role::Foam,
                    2 => Role::Subtext,
                    3 => Role::Love,
                    4 => Role::Muted,
                    5 => Role::Text,
                    _ => Role::Border,
                };
                let clipped = j + 1 == graph.width as usize && g.cells.len() > j + 1;
                let ch = match (clipped, ascii) {
                    (true, true) => '>',
                    (true, false) => '…',
                    (_, true) => cell.ch_ascii,
                    _ => cell.ch_unicode,
                };
                b[(graph.x + j as u16, graph.y + y)]
                    .set_char(ch)
                    .set_style(t.text())
                    .set_fg(t.color(role));
            }
            let prefix = self.badges(&c.oid, subject.width, t);
            let label = format!("{prefix}{}", c.subject);
            line(subject, y, b, style, &ellipsize(&label, subject.width, t));
            line(
                author,
                y,
                b,
                style,
                &ellipsize(&c.author_name, aw.saturating_sub(1), t),
            );
            line(
                when,
                y,
                b,
                style,
                &relative(self.now_epoch_secs, c.author_timestamp, dw, l),
            );
            line(hash, y, b, style, short(&c.oid));
        }
    }
}

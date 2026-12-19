#![deny(unsafe_code)]
//! Pure projection of cached history. Only last-frame geometry changes here.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::Tier;
use LogLayoutMode::*;
use ratatui_core::text::Line;
use system::{
    cursor::{CursorState, paint_row_bg},
    empty::EmptyState,
    hint_bar::*,
    panel::{Panel, PanelGroup},
    screen_frame::*,
    table::*,
};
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
    system::wrap::display(s, t.tier()).into_owned()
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
        ThreePane | TwoPane if !open && w >= 100 => {
            let v = PanelGroup::split_horizontal(r, &[(0, 65), (0, 35)], 1);
            [empty, v[0], v[1]]
        }
        ThreePane => {
            let v = PanelGroup::split_horizontal(r, &[(22, 0), (30, 1), (35, 0)], 1);
            [v[0], v[1], v[2]]
        }
        TwoPane => {
            let v = PanelGroup::split_horizontal(r, &[(30, 2), (27, 1)], 1);
            [empty, v[0], v[1]]
        }
        TwoPaneBranchesTop => {
            let (top, d) = if g.height >= 22 { stack(r) } else { (r, empty) };
            let v = PanelGroup::split_horizontal(top, &[(branch_width, 0), (30, 1)], 1);
            [v[0], v[1], d]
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
        if let Some(diff) = &self.diff {
            return diff.draw(r, b, t, l);
        }
        let mut g = Geometry {
            width: r.width,
            height: r.height,
            ..Geometry::default()
        };
        if r.height < 3 || r.width == 0 {
            self.geometry.set(g);
            return;
        }
        let layout = ScreenFrame::plan(r);
        let content = layout.body;
        let (primary, meta) = self.context(l);
        let status = self.status(l);
        paint_context_bar(
            layout.context,
            &primary,
            &meta,
            status
                .as_ref()
                .map(|(msg, k, extra)| (msg.as_str(), *k, extra.as_str())),
            t,
            b,
        );
        let open = self.open(r.width);
        let [tree, table, details] = panes(content, g, open, self.focus);
        if !tree.is_empty() {
            let rows = self.shared_rows(l);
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
        if let Some(o) = &self.overlay {
            o.draw(r, b, t, l, self);
            return;
        }
        let bar = if self.remote_busy {
            l.tr("Esc: cancel · F2: menu", "Esc: отмена · F2: меню")
        } else if self.rebase_state.as_ref().is_some_and(rebase_modal::halted) {
            l.tr(
                "F2: continue / abort · F3: diff",
                "F2: продолжить / прервать · F3: изменения",
            )
        } else if self.rebase_state.is_some() {
            l.tr("F2: recover", "F2: восстановить")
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
        } else {
            l.tr("b: branches · f: family · /: filter · Ctrl+G: go to · t: tag · F2: menu · F3: diff · Ctrl+Z: undo","b: ветки · f: семья · /: фильтр · Ctrl+G: перейти · t: тег · F2: меню · F3: изменения · Ctrl+Z: отмена")
        };
        let live = self.live_bar(bar);
        let mut hints = hint_entries(&live);
        if r.width < 104 {
            hints.push(HintEntry {
                key: "?",
                label: l.tr("help", "справка"),
                priority: 0,
                is_help: true,
            });
        }
        HintBar::paint(layout.hints, &hints, false, t, b);
    }
    fn status(&self, l: UiLang) -> Option<(String, StatusKind, String)> {
        if self.remote_busy {
            return Some((
                self.remote_progress(l),
                StatusKind::Progress,
                format!(
                    "{}: {}",
                    self.shortcut("cancel", "Esc"),
                    l.tr("cancel", "отмена")
                ),
            ));
        }
        if let Some((en, ru)) = &self.notice {
            let msg = self.live_notice(l.tr(en, ru));
            let kind = if self.last_remote_error_output.is_some() || en.contains("failed") {
                StatusKind::Error
            } else if en.contains("complete") || en.starts_with("Fetched") {
                StatusKind::Success
            } else {
                StatusKind::Info
            };
            let (msg, extra) = msg.split_once(" · ").unwrap_or((&msg, ""));
            return Some((msg.into(), kind, extra.into()));
        }
        let s = self.rebase_state.as_ref()?;
        let banner = rebase_modal::banner_with_subject(
            s,
            l,
            rebase_modal::halt_index(s)
                .and_then(|i| s.steps.get(i))
                .and_then(|step| self.rebase_step_subjects.get(&step.oid))
                .map(String::as_str),
        );
        Some((
            banner.split(" · F2").next()?.replace(" (F2)", ""),
            StatusKind::Warning,
            String::new(),
        ))
    }
    fn context(&self, l: UiLang) -> (String, String) {
        let location = if let Some(s) = &self.rebase_state {
            format!(
                "{}{}",
                self.rebase_place_badge
                    .as_ref()
                    .map(|b| format!("{b} : "))
                    .unwrap_or_default(),
                s.branch
            )
        } else if let Some(refs) = &self.refs {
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
        let mut parts = vec![history_ops::count(n, l)];
        if self.rebase_state.is_some() {
            parts.insert(0, l.tr("rebasing", "перебазирование").into());
        }
        if self.streaming {
            parts.push(l.tr("loading more", "догрузка").into());
        }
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
        (location, parts.join(" · "))
    }
    fn table(&self, r: Rect, b: &mut Buffer, t: &Theme, l: UiLang, author: bool) {
        let focused = self.focus == Pane::Table;
        let inner = Panel::paint(r, l.tr("Commits", "Коммиты"), focused, t, b);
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
            .map(|g| g.cells.len())
            .max()
            .unwrap_or(2)
            .min(14) as u16;
        if self.commits.is_empty() && !self.streaming {
            let filtered = self.filter != LogFilter::default();
            EmptyState::paint(
                inner,
                if filtered {
                    l.tr("No commits match the filter", "Нет коммитов по фильтру")
                } else {
                    l.tr("No commits", "Нет коммитов")
                },
                filtered.then(|| l.tr("Ctrl+U: clear", "Ctrl+U: сбросить")),
                t,
                b,
            );
            return;
        }
        let ascii = t.tier() == Tier::T0;
        let gutter = u16::from(ascii && inner.x == r.x + 1);
        let (_, inner) = split(inner, gutter);
        let marks = u16::from(!self.marks.is_empty() || self.rebase_state.is_some());
        let col = |id, title: &str, min, weight, drop_rank| TableCol {
            id,
            title: title.into(),
            min,
            weight,
            drop_rank,
            align: if id == "date" {
                TableAlign::Right
            } else {
                TableAlign::Left
            },
            truncate: TruncateMode::Tail,
        };
        let dw = if inner.width >= 85 {
            16
        } else if inner.width >= 74
            && self
                .commits
                .iter()
                .skip(start)
                .take(height)
                .all(|c| self.now_epoch_secs.saturating_sub(c.author_timestamp) < 604800)
        {
            8
        } else {
            10
        };
        // A fixed minimum and zero weight keep visible authors whole or drop
        // the column first. Only names beyond the 14-cell cap can truncate.
        let author_width = if author {
            self.commits
                .iter()
                .skip(start)
                .take(height)
                .map(|c| Line::raw(&c.author_name).width())
                .max()
                .unwrap_or_default()
                .clamp(6, 14) as u16
        } else {
            inner.width
        };
        let cols = [
            col("graph", "", graph_width + marks, 0, None),
            col("subject", l.tr("Subject", "Тема"), 28, 1, None),
            col("author", l.tr("Author", "Автор"), author_width, 0, Some(0)),
            col("date", l.tr("Date", "Дата"), dw, 0, Some(1)),
            col("hash", l.tr("Hash", "Хеш"), 7, 0, Some(2)),
        ];
        let geom = TableGeometry::plan(inner.width, &cols);
        paint_table_header(inner, &geom, &cols, t, b);
        let Some(subject) = geom.columns.get(1) else {
            return;
        };
        for (i, c) in self.commits.iter().enumerate().skip(start).take(height) {
            let y = inner.y + (i - start + 1) as u16;
            let row = Rect {
                height: 1,
                y,
                ..inner
            };
            let selected = i == self.cursor;
            let state = match (selected, focused) {
                (true, true) => CursorState::Active,
                (true, false) => CursorState::Inactive,
                _ => CursorState::None,
            };
            paint_row_bg(
                Rect::new(r.x + 1, y, r.width.saturating_sub(2), 1),
                state,
                t,
                b,
            );
            let budget = subject
                .width
                .saturating_sub(Line::raw(&c.subject).width().min(8) as u16);
            let prefix = self.badges(&c.oid, budget, subject.width >= 50, t);
            let label = format!("{prefix}{}", c.subject);
            let date = relative(self.now_epoch_secs, c.author_timestamp, dw, l);
            paint_table_row(
                row,
                &geom,
                &cols,
                &["", &label, &c.author_name, &date, short(&c.oid)],
                t,
                b,
            );
            if !selected {
                for span in &geom.columns {
                    let ink = match span.index {
                        2 | 3 => t.context_primary(),
                        4 => t.context_muted(),
                        _ => continue,
                    };
                    b.set_style(Rect::new(row.x + span.x, y, span.width, 1), ink);
                }
                if !prefix.is_empty() {
                    b.set_style(
                        Rect::new(
                            row.x + subject.x,
                            y,
                            subject.width.min(Line::raw(&prefix).width() as u16),
                            1,
                        ),
                        t.ref_badge(),
                    );
                }
            }
            if marks > 0 {
                let mark = if self.marks.contains(&c.oid) {
                    "*"
                } else {
                    self.rebase_state
                        .as_ref()
                        .map_or(" ", |s| rebase_modal::marker(s, &c.oid, ascii))
                };
                b[(row.x, y)].set_symbol(mark);
            }
            for (j, cell) in self.graph_rows[i]
                .visible(geom.columns[0].width.saturating_sub(marks) as usize)
                .enumerate()
            {
                let target = &mut b[(row.x + marks + j as u16, y)];
                target.set_char(if ascii {
                    cell.ch_ascii
                } else {
                    cell.ch_unicode
                });
                if !selected {
                    target.set_fg(t.graph_lane(cell.lane_color as usize));
                }
            }
        }
    }
}
pub(super) fn hint_entries(bar: &str) -> Vec<HintEntry<'_>> {
    bar.split(" · ")
        .filter_map(|s| s.split_once(": "))
        .enumerate()
        .map(|(i, (key, label))| HintEntry {
            key,
            label,
            priority: i as u8,
            is_help: false,
        })
        .collect()
}
pub(crate) fn fit_hint_bar(segments: &[&str], sep: &str, max_width: u16) -> String {
    let mut result = String::new();
    let mut used = 0;
    for segment in segments.iter().filter(|s| !s.is_empty()) {
        let join = if result.is_empty() { "" } else { sep };
        used += Line::raw(join).width() + Line::raw(*segment).width();
        if used > usize::from(max_width) {
            break;
        }
        result.push_str(join);
        result.push_str(segment);
    }
    result
}
pub(crate) fn format_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut result = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            result.push(' ');
        }
        result.push(c);
    }
    result
}

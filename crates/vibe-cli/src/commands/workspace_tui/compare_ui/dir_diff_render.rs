#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::system::wrap;
use dir_diff::Problem;
use unicode_width::UnicodeWidthStr;

impl DirDiffModal {
    pub fn draw(&mut self, area: Rect, t: &Theme, l: UiLang, b: &mut Buffer) {
        self.draw_with_map(area, t, l, b, &dir_diff::DEFAULTS);
    }
    pub fn draw_with_map(
        &mut self,
        area: Rect,
        t: &Theme,
        l: UiLang,
        b: &mut Buffer,
        map: &vibe_actions::Keymap,
    ) {
        let title = l.tr("Directory comparison", "Сравнение каталогов");
        let s = SystemStyle(t);
        let (left, right, method) = match &self.source {
            DirDiffSource::Dirs {
                left_label,
                right_label,
                method,
                ..
            } => (
                left_label.as_str(),
                right_label.as_str(),
                match method {
                    DirCompareMethod::Quick => {
                        l.tr("quick (size and date)", "быстро (размер и дата)")
                    }
                    DirCompareMethod::SizeOnly => l.tr("by size", "по размеру"),
                    DirCompareMethod::ThoroughSha256 => l.tr("by content", "по содержимому"),
                },
            ),
            DirDiffSource::RevisionVsWorktree { rev_label, .. } => (
                rev_label.as_str(),
                l.tr("Worktree", "Рабочее дерево"),
                l.tr("revision", "ревизия"),
            ),
        };
        let a = Panel::paint(area, &format!("{title}: {method}"), true, t, b);
        let side = usize::from(a.width.saturating_sub(4) / 2);
        text(
            line(a, 0),
            &format!(
                "{} {} {}",
                truncate_tail(left, side, t.tier()),
                wrap::display("→", t.tier()),
                truncate_tail(right, side, t.tier())
            ),
            s.heading(),
            t,
            b,
        );
        let mut bar = line(a, 1);
        for (i, name) in [
            l.tr("All", "Все"),
            l.tr("Left only", "Только слева"),
            l.tr("Right only", "Только справа"),
            l.tr("Different", "Разные"),
            l.tr("Equal", "Равные"),
        ]
        .into_iter()
        .enumerate()
        {
            if i != 0 {
                text(
                    bar,
                    if t.tier() == Tier::T0 { " | " } else { " · " },
                    s.text(),
                    t,
                    b,
                );
                let gap = bar.width.min(3);
                bar.x += gap;
                bar.width -= gap;
            }
            let value = format!("{name}: {}", self.counts[i]);
            let active = self.filter as usize == i;
            text(
                bar,
                &value,
                if active { s.active() } else { s.text() },
                t,
                b,
            );
            let w = bar.width.min(value.width() as u16);
            bar.x += w;
            bar.width -= w;
        }
        let mut status = format!("{}: {}", l.tr("Marked", "Отмечено"), self.marks.len());
        if self.editing || !self.query.is_empty() {
            status.push_str("  /");
            status.push_str(&self.query);
            if self.editing {
                status.push('_');
            }
        }
        text(
            line(a, 2),
            &status,
            if self.editing { s.active() } else { s.muted() },
            t,
            b,
        );
        self.viewport = Rect::new(
            a.x,
            a.y.saturating_add(4),
            a.width,
            a.height.saturating_sub(6),
        );
        let viewport = self.viewport;
        if self.busy() {
            paint_loading(
                viewport,
                if self.copying.is_some() {
                    l.tr("Copying...", "Копирование...")
                } else {
                    l.tr("Comparing...", "Сравнение...")
                },
                t,
                b,
            );
        } else if self.visible.is_empty() {
            EmptyState::paint(
                viewport,
                l.tr("No matching files", "Нет подходящих файлов"),
                Some(l.tr("a: all  /: filter", "a: все  /: фильтр")),
                t,
                b,
            );
        } else {
            columns(
                line(a, 3),
                [
                    "",
                    l.tr("Status", "Статус"),
                    l.tr("Relative path", "Путь"),
                    l.tr("Left", "Слева"),
                    l.tr("Right", "Справа"),
                ],
                s.column_header(),
                s.column_header(),
                t,
                b,
            );
            for (n, &i) in self
                .visible
                .iter()
                .skip(self.offset())
                .take(viewport.height.into())
                .enumerate()
            {
                let row = &self.rows[i];
                let selected = n + self.offset() == self.cursor;
                let area = line(viewport, n as u16);
                let style = if selected {
                    paint_row_bg(area, CursorState::Active, t, b);
                    s.active()
                } else {
                    s.text()
                };
                let ascii = t.tier() == Tier::T0;
                let (sign, ink) = match row.status {
                    DirEntryStatus::Different => {
                        (if ascii { "!=" } else { "≠" }, t.diff_modified_sign())
                    }
                    DirEntryStatus::LeftOnly => {
                        (if ascii { "<" } else { "←" }, t.diff_removed_sign())
                    }
                    DirEntryStatus::RightOnly => {
                        (if ascii { ">" } else { "→" }, t.diff_added_sign())
                    }
                    DirEntryStatus::Equal => ("=", t.dim()),
                };
                let size = |n: Option<u64>| {
                    n.map_or_else(
                        || if ascii { "-" } else { "—" }.into(),
                        |n| super::super::changes::display_size(n, l),
                    )
                };
                let mark = if self.marks.contains(&i) {
                    "[x]"
                } else {
                    "[ ]"
                };
                columns(
                    area,
                    [
                        mark,
                        sign,
                        &row.rel_path,
                        &size(row.left_size),
                        &size(row.right_size),
                    ],
                    style,
                    if selected { style } else { ink },
                    t,
                    b,
                );
            }
        }
        let receipt = if !self.report.receipts.is_empty() {
            format!(
                "{}: {} | {}: {}",
                l.tr("Created", "Создано"),
                self.report.created,
                l.tr("Undo via Local History", "Отмена через локальную историю"),
                self.report.receipts.len()
            )
        } else if self.report.created != 0 {
            format!("{}: {}", l.tr("Created", "Создано"), self.report.created)
        } else {
            String::new()
        };
        text(
            line(a, a.height.saturating_sub(2)),
            &receipt,
            s.heading(),
            t,
            b,
        );
        let mut shortcuts = vec![
            ("open.diff", l.tr("compare", "сравнить")),
            ("filter.text", l.tr("filter", "фильтр")),
            ("close", l.tr("close", "закрыть")),
            ("sync", l.tr("sync right", "синхронизировать вправо")),
            ("copy.right", l.tr("copy right", "копировать вправо")),
            ("mark", l.tr("mark", "метка")),
        ];
        if matches!(self.source, DirDiffSource::Dirs { .. }) {
            shortcuts.push(("copy.left", l.tr("copy left", "копировать влево")));
            shortcuts.push(("method.cycle", l.tr("method", "метод")));
        }
        let keys: Vec<_> = shortcuts
            .iter()
            .map(|(id, _)| {
                let addr = vibe_actions::ActionAddr::new("vibe.files.compare", *id)
                    .expect("comparison action");
                map.bindings_for(&addr)
                    .first()
                    .map(|binding| vibe_actions::format_chord(&binding.chord))
            })
            .collect();
        let mut hints = if self.editing {
            vec![
                hint("Enter", l.tr("keep", "принять"), 0),
                hint("Esc", l.tr("clear", "очистить"), 1),
            ]
        } else {
            shortcuts
                .iter()
                .zip(&keys)
                .enumerate()
                .filter_map(|(i, ((_, label), key))| Some(hint(key.as_deref()?, label, i as u8)))
                .collect()
        };
        hints.push(HintEntry {
            key: "?",
            label: l.tr("Help", "Справка"),
            priority: 255,
            is_help: true,
        });
        HintBar::paint(line(a, a.height.saturating_sub(1)), &hints, true, t, b);
        if let Some(problem) = &self.problem {
            let (what, why, fix) = match problem {
                Problem::ReadOnly => (
                    l.tr("Cannot copy to the left", "Копирование влево невозможно"),
                    l.tr(
                        "Git revisions are read-only",
                        "Ревизии Git доступны только для чтения",
                    ),
                    l.tr("Copy to the worktree instead", "Копируйте в рабочее дерево"),
                ),
                Problem::Load(e) => (
                    l.tr("Comparison failed", "Ошибка сравнения"),
                    e.as_str(),
                    l.tr(
                        "Check paths and permissions, then reopen",
                        "Проверьте пути и права и откройте снова",
                    ),
                ),
                Problem::Copy(e) => (
                    l.tr("Copy stopped", "Копирование остановлено"),
                    e.as_str(),
                    l.tr(
                        "Check source, permissions and Local History limits",
                        "Проверьте источник, права и лимиты локальной истории",
                    ),
                ),
            };
            Modal::paint(
                area,
                &ModalSpec {
                    kind: ModalKind::Message,
                    title: what,
                    blocks: vec![
                        ModalBlock::Paragraph(why),
                        ModalBlock::Note(fix),
                        ModalBlock::Note(&receipt),
                    ],
                    buttons: vec![],
                    focused_button: 0,
                    max_width: 72,
                    max_height: 18,
                    hint_entries: vec![hint("Esc", l.tr("dismiss", "закрыть"), 0)],
                },
                t,
                b,
            );
        }
    }
}
fn columns(a: Rect, values: [&str; 5], style: Style, ink: Style, t: &Theme, b: &mut Buffer) {
    if a.width < 12 || a.is_empty() {
        return;
    }
    let number = if a.width >= 90 {
        16
    } else if a.width >= 46 {
        10
    } else {
        0
    };
    let path = a.width - 12 - number * 2;
    let mut x = a.x + 1;
    for (i, (value, width)) in values
        .into_iter()
        .zip([4, 7, path, number, number])
        .enumerate()
    {
        let shift = if i >= 3 {
            width.saturating_sub(value.width() as u16)
        } else {
            0
        };
        text(
            Rect::new(x + shift, a.y, width - shift, 1),
            value,
            if i == 1 { ink } else { style },
            t,
            b,
        );
        x += width;
    }
}

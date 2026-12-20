#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
impl CommitScreenState {
    pub(super) fn draw_left(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        submit_key: &str,
        narrow: bool,
        rows: &[Row],
    ) {
        let disabled = self.disabled_reason(lang);
        let btn_lines = super::super::remote_modal::button_lines(
            self, area.width, theme, lang, submit_key, disabled,
        );
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Min(6),
                C::Length(self.message_height(area.height)),
                C::Length(
                    btn_lines
                        .len()
                        .min(area.height.saturating_sub(8) as usize)
                        .max(3) as u16,
                ),
            ])
            .split(area);
        let title = if narrow {
            lang.tr(
                "Changes · Tab: switch slot",
                "Изменения · Tab: сменить слот",
            )
        } else {
            lang.tr("Changes", "Изменения")
        };
        use crate::commands::tree::tui::ui::system::panel::PanelSpec;
        let inner = Panel::paint_spec(
            areas[0],
            PanelSpec {
                title: title,
                focused: self.focus == CommitFocus::Tree && self.overlay.is_none(),
                min_content_width: 30.min(areas[0].width.saturating_sub(2)),
            },
            theme,
            buf,
        )
        .inner;
        if self.snapshot.is_some() && rows.is_empty() {
            let empty = if self.filter.is_empty() {
                lang.tr("No local changes", "Нет локальных изменений")
            } else {
                lang.tr("No files match the filter", "Нет файлов по фильтру")
            };
            EmptyState::paint(inner, empty, None, theme, buf);
        }
        let mut legend = false;
        let start = self
            .cursor
            .saturating_sub(inner.height.saturating_sub(2) as usize);
        for (y, (i, row)) in rows
            .iter()
            .enumerate()
            .skip(start)
            .take(inner.height.saturating_sub(1) as usize)
            .enumerate()
        {
            let states: Vec<_> = if self.staging() {
                vec![]
            } else {
                row.paths
                    .iter()
                    .map(|p| self.row_state(p, row.list.as_deref()))
                    .collect()
            };
            let check = if row.pair == super::super::DiffPair::HeadIndex {
                "[x]"
            } else if row.pair == super::super::DiffPair::IndexDisk {
                "[ ]"
            } else if row.category == 7 {
                "[x]"
            } else if matches!(row.category, 1 | 5 | 6 | 8..=11) {
                "   "
            } else if states.iter().all(|s| *s == CheckState::Unchecked) {
                "[ ]"
            } else if states.iter().all(|s| *s == CheckState::Checked) {
                "[x]"
            } else {
                "[-]"
            };
            let label = match row.category {
                1 => lang.tr("Conflicts", "Конфликты"),
                2 if self.staging() => lang.tr("Staged", "В индексе"),
                3 if self.staging() => lang.tr("Unstaged", "Вне индекса"),
                4 if self.staging() => lang.tr("Untracked", "Неотслеживаемые"),
                2 => lang.tr("Changes", "Изменения"),
                4 => lang.tr("Unversioned files", "Неотслеживаемые"),
                5 => lang.tr("Shelf", "Полка"),
                7 if row.depth == 0 => lang.tr("Last commit", "Последний коммит"),
                _ => &row.label,
            };
            let empty_shelf =
                row.category == 5 && self.snapshot.as_ref().is_none_or(|s| s.shelves.is_empty());
            let mark = if row.path.is_some() || empty_shelf || matches!(row.category, 6 | 10) {
                " "
            } else if self.collapsed.contains(&row.key) {
                if theme.tier() == Tier::T0 {
                    ">"
                } else {
                    theme.glyphs().fold_collapsed
                }
            } else if theme.tier() == Tier::T0 {
                "v"
            } else {
                theme.glyphs().fold_expanded
            };
            let active = row.depth == 0
                && self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| row.list.as_ref() == Some(&s.lists.active_id));
            let count = if row.category == 5 {
                format!(
                    " ({})",
                    self.snapshot.as_ref().map_or(0, |s| s.shelves.len())
                )
            } else if matches!(row.category, 1 | 4) {
                format!(" ({})", row.paths.len())
            } else if matches!(row.category, 9 | 10) {
                String::new()
            } else if row.path.is_none() {
                format!(" ({})", plural_files_for(row.paths.len(), lang))
            } else {
                String::new()
            };
            let entry = self.snapshot.as_ref().and_then(|s| {
                s.repo
                    .changes
                    .entries
                    .iter()
                    .find(|e| row.path.as_ref() == Some(&e.rel_path))
            });
            let (mut kind, mut color) = entry.map_or(("", theme.text()), |e| match e.kind {
                _ if e.old_path.is_some() => ("R ", theme.text()),
                ChangeKind::Added => ("A ", theme.success()),
                ChangeKind::Deleted => ("D ", theme.danger()),
                ChangeKind::Renamed => ("R ", theme.text()),
                ChangeKind::Untracked => ("? ", theme.dim()),
                _ => ("M ", theme.warning()),
            });
            if row.category == 8 {
                kind = "U ";
                color = theme.danger();
            }
            let name = entry.and_then(|e| e.old_path.as_ref()).map_or_else(
                || clean_text(label),
                |old| {
                    format!(
                        "{} {} {}",
                        clean_text(old.rsplit('/').next().unwrap_or(old)),
                        if theme.tier() == Tier::T0 {
                            "->"
                        } else {
                            "→"
                        },
                        clean_text(label)
                    )
                },
            );
            let header = row.list.as_deref().filter(|_| row.depth == 0);
            let slot = header.and_then(|id| self.list_slot(id));
            let digit = slot.map_or_else(String::new, |n| format!("[{n}] "));
            let prefix = format!(
                "{digit}{}{} {} {}",
                "  ".repeat(row.depth),
                check,
                mark,
                kind
            );
            let active = if active {
                lang.tr(" · active", " · активный")
            } else {
                ""
            };
            let edited = header.is_some_and(|id| self.inactive_edit(id));
            let mut suffix = if edited {
                lang.tr(
                    " · edited in inactive list",
                    " · правка в неактивном списке",
                )
                .into()
            } else {
                format!("{active}{count}")
            };
            if row.category == 8
                && self.snapshot.as_ref().is_some_and(|s| {
                    s.repo
                        .conflicts
                        .entries
                        .iter()
                        .any(|e| row.path.as_ref() == Some(&e.rel_path) && e.has_markers)
                })
            {
                suffix.push_str(lang.tr(" · both modified", " · изменён с обеих сторон"));
            }
            if !self.staging() && row.category != 8 && entry.is_some_and(|e| e.staged_outside_vwt) {
                suffix = lang.tr(" · partly staged", " · часть в индексе").into();
                if Line::raw(format!("{prefix}{name}{suffix}")).width() > inner.width as usize {
                    suffix = lang.tr(" [P]", " [И]").into();
                    legend = true;
                }
            }
            let mut compact_split = None;
            if let (Some(path), Some(id), Some(s)) = (&row.path, &row.list, &self.snapshot)
                && let Some(edits) = s.files.get(path)
            {
                let n = edits.iter().filter(|e| &e.owner == id).count();
                let total = edits.len();
                if n < total {
                    compact_split = Some(format!(" ({n}/{total}){suffix}"));
                    suffix = format!(
                        " ({n} {} {total} {}){suffix}",
                        lang.tr("of", "из"),
                        lang.tr("hunks", "кусков")
                    );
                }
            }
            let state = if i != self.cursor {
                CursorState::None
            } else if self.focus == CommitFocus::Tree && self.overlay.is_none() {
                CursorState::Active
            } else {
                CursorState::Inactive
            };
            let row_area = paint_row_bg(
                Rect::new(inner.x, inner.y + y as u16, inner.width, 1),
                state,
                theme,
                buf,
            );
            let width = row_area.width as usize;
            let base = format!("{prefix}{name}");
            if Line::raw(format!("{base}{suffix}")).width() > width {
                if edited {
                    let compact = lang.tr(" · inactive edit", " · неакт. правка");
                    let reserve = Line::raw(&prefix).width() + Line::raw(&name).width().min(18);
                    suffix = if reserve + Line::raw(compact).width() <= width {
                        compact.into()
                    } else {
                        String::new()
                    };
                } else if let Some(short) = compact_split {
                    suffix = short;
                } else if !count.is_empty() {
                    suffix = count;
                }
            }
            let suffix = display(&suffix, theme.tier());
            let label = if Line::raw(suffix.as_ref()).width() + Line::raw(&prefix).width() < width {
                format!(
                    "{}{suffix}",
                    truncate_tail(
                        &base,
                        width - Line::raw(suffix.as_ref()).width(),
                        theme.tier()
                    )
                )
            } else {
                truncate_tail(&base, width, theme.tier())
            };
            let style = match state {
                CursorState::Active => SystemStyle(theme).active(),
                CursorState::Inactive => SystemStyle(theme).inactive(),
                _ => theme.text(),
            };
            let style = match slot {
                Some(n) if theme.tier() != Tier::T0 => style.fg(theme.changelist_color(n)),
                _ => style,
            };
            buf.set_stringn(row_area.x, row_area.y, label, width, style);
            if !kind.is_empty() && state == CursorState::None {
                let x = row_area.x + Line::raw(&prefix).width() as u16 - 2;
                if x < inner.right() {
                    buf.set_stringn(x, inner.y + y as u16, kind, 1, color);
                }
            }
        }
        if legend && inner.height > 0 {
            Paragraph::new(lang.tr(
                "[P] Partly staged outside vwt",
                "[И] Часть в индексе вне vwt",
            ))
            .style(theme.dim())
            .render(Rect::new(inner.x, inner.bottom() - 1, inner.width, 1), buf);
        }
        let count = self.message.subject_len();
        let title = format!(
            "{} {count}/72{}",
            lang.tr("Commit message", "Сообщение коммита"),
            if count > 72 {
                " !"
            } else if count > 50 {
                " ~"
            } else {
                ""
            }
        );
        let inner = Panel::paint(
            areas[1],
            &title,
            self.focus == CommitFocus::Message && self.overlay.is_none(),
            theme,
            buf,
        );
        self.message
            .draw(inner, buf, theme, self.focus == CommitFocus::Message);
        Paragraph::new(btn_lines)
            .style(if disabled.is_some() {
                theme.dim()
            } else {
                theme.text()
            })
            .render(areas[2], buf);
    }
}

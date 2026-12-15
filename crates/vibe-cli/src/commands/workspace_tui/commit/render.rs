//! Rendering and tree projection use the controller's accepted snapshot only.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::changes::plural_files_for;
use super::{CheckState, CommitFocus, CommitScreenState, ConfirmAction, Overlay};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Theme, Tier},
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint as C, Direction, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::{
    block::Block,
    paragraph::{Paragraph, Wrap},
};
use vibe_wt::git_client::{ChangeKind, DEFAULT_CHANGELIST_ID};
pub(super) struct Row {
    pub key: String,
    pub label: String,
    pub depth: usize,
    pub path: Option<String>,
    pub list: Option<String>,
    pub paths: Vec<String>,
    pub category: u8,
}
impl CommitScreenState {
    pub(super) fn message_height(&self, height: u16) -> u16 {
        if height < 20 {
            return 6.min(height.saturating_sub(8));
        }
        (self.message.lines.len().min(u16::MAX as usize) as u16 + 2)
            .clamp(7, (height / 3).max(7))
            .min(height.saturating_sub(8))
    }
    pub(crate) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        submit_key: &str,
    ) {
        if area.is_empty() {
            return;
        }
        let conflict = self
            .snapshot
            .as_ref()
            .and_then(|s| s.repo.conflicts.in_progress);
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Length(1),
                C::Length(u16::from(conflict.is_some())),
                C::Min(0),
                C::Length(1),
            ])
            .split(area);
        Paragraph::new(cells(
            &self.context_line(area.width, theme, lang),
            areas[0].width,
        ))
        .style(theme.title())
        .render(areas[0], buf);
        if let (Some(op), Some(s)) = (conflict, &self.snapshot) {
            let name = match op {
                vibe_wt::git_client::ConflictOpKind::Merge => lang.tr("Merge", "Слияние"),
                vibe_wt::git_client::ConflictOpKind::Rebase => lang.tr("Rebase", "Перебазирование"),
                vibe_wt::git_client::ConflictOpKind::CherryPick => {
                    lang.tr("Cherry-pick", "Перенос коммита")
                }
                vibe_wt::git_client::ConflictOpKind::Revert => lang.tr("Revert", "Обратный коммит"),
            };
            Paragraph::new(format!(
                "{name}: {} · {}",
                plural_files_for(s.repo.conflicts.entries.len(), lang),
                lang.tr("F2: Continue / Abort", "F2: Продолжить / Прервать")
            ))
            .style(theme.warning())
            .render(areas[1], buf);
        }
        let narrow = area.width < 64;
        if narrow {
            if self.focus == CommitFocus::Diff {
                self.draw_diff(areas[2], buf, theme, lang, true);
            } else {
                self.draw_left(areas[2], buf, theme, lang, submit_key, true);
            }
        } else {
            let panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([C::Length((area.width * 38 / 100).clamp(32, 50)), C::Min(0)])
                .split(areas[2]);
            self.draw_left(panes[0], buf, theme, lang, submit_key, false);
            self.draw_diff(panes[1], buf, theme, lang, false);
        }
        let hint = if self.focus == CommitFocus::Message {
            format!(
                "{} · {submit_key}: {} · Tab: {} · Esc: {}",
                self.ctrl_z_hint(lang),
                lang.tr("Commit", "Коммит"),
                lang.tr("next pane", "следующая панель"),
                lang.tr("tree", "дерево")
            )
        } else {
            format!(
                "{} · {}",
                self.ctrl_z_hint(lang),
                lang.tr(
                    "F8: Rollback · Space: check · Ctrl+K: message · g: group · F2: menu · F4: files",
                    "F8: Откат · Пробел: отметить · Ctrl+K: сообщение · g: группы · F2: меню · F4: файлы"
                )
            )
        };
        Paragraph::new(hint)
            .style(theme.dim())
            .render(areas[3], buf);
        if self.overlay.is_some() {
            self.draw_overlay(areas[2], buf, theme, lang);
        }
    }
    fn draw_left(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        submit_key: &str,
        narrow: bool,
    ) {
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Min(6),
                C::Length(self.message_height(area.height)),
                C::Length(4),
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
        let block =
            Block::bordered()
                .title(title)
                .border_style(if self.focus == CommitFocus::Tree {
                    theme.accent()
                } else {
                    theme.border()
                });
        let inner = block.inner(areas[0]);
        block.render(areas[0], buf);
        let rows = self.rows();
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
            let states: Vec<_> = row
                .paths
                .iter()
                .map(|p| {
                    self.raw_hunks.get(p).map_or_else(
                        || self.selection.state_for(p, false),
                        |h| self.selection.state_for_raw_hunks(p, h),
                    )
                })
                .collect();
            let check = if row.category == 5 {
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
                2 => lang.tr("Changes", "Изменения"),
                4 => lang.tr("Unversioned files", "Неотслеживаемые"),
                5 => lang.tr("Shelf", "Полка"),
                _ => &row.label,
            };
            let empty_shelf =
                row.category == 5 && self.snapshot.as_ref().is_none_or(|s| s.shelves.is_empty());
            let mark = if row.path.is_some() || empty_shelf {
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
            let (kind, color) = entry.map_or(("", theme.text()), |e| match e.kind {
                _ if e.old_path.is_some() => ("R ", theme.accent()),
                ChangeKind::Added => ("A ", theme.success()),
                ChangeKind::Deleted => ("D ", theme.danger()),
                ChangeKind::Renamed => ("R ", theme.accent()),
                ChangeKind::Untracked => ("? ", theme.dim()),
                _ => ("M ", theme.warning()),
            });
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
            let prefix = format!("{}{} {} {}", "  ".repeat(row.depth), check, mark, kind);
            let active = if active {
                lang.tr(" · active", " · активный")
            } else {
                ""
            };
            let mut suffix = format!("{active}{count}");
            if entry.is_some_and(|e| e.staged_outside_vwt) {
                suffix = lang.tr(" · partly staged", " · часть в индексе").into();
                if Line::raw(format!("{prefix}{name}{suffix}")).width() > inner.width as usize {
                    suffix = lang.tr(" [P]", " [И]").into();
                    legend = true;
                }
            }
            let available = inner
                .width
                .saturating_sub(Line::raw(format!("{prefix}{suffix}")).width() as u16);
            let name = if Line::raw(&name).width() > available as usize && row.path.is_some() {
                format!("{}…", cells(&name, available.saturating_sub(1)))
            } else {
                name
            };
            let label = format!("{prefix}{name}{suffix}");
            buf.set_stringn(
                inner.x,
                inner.y + y as u16,
                cells(&label, inner.width),
                inner.width as usize,
                if i == self.cursor {
                    theme.row_selection()
                } else {
                    theme.text()
                },
            );
            if !kind.is_empty() {
                let x = inner.x + Line::raw(&prefix).width() as u16 - 2;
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
        let block = Block::bordered()
            .title(format!(
                "{} {count}/72{}",
                lang.tr("Commit message", "Сообщение коммита"),
                if count > 72 {
                    " !"
                } else if count > 50 {
                    " ~"
                } else {
                    ""
                }
            ))
            .border_style(if self.focus == CommitFocus::Message {
                theme.accent()
            } else {
                theme.border()
            });
        let inner = block.inner(areas[1]);
        block.render(areas[1], buf);
        let offset = self
            .message
            .row
            .saturating_sub(inner.height.saturating_sub(1) as usize);
        let mut lines = self.message.lines.clone();
        if self.focus == CommitFocus::Message {
            let byte = lines[self.message.row]
                .char_indices()
                .nth(self.message.col)
                .map_or(lines[self.message.row].len(), |(i, _)| i);
            lines[self.message.row].insert(byte, '|');
        }
        Paragraph::new(
            lines
                .into_iter()
                .skip(offset)
                .map(|s| Line::raw(clean_text(&s)))
                .collect::<Vec<_>>(),
        )
        .render(inner, buf);
        let reason = self
            .notice
            .as_deref()
            .or_else(|| self.disabled_reason(lang))
            .unwrap_or("");
        let summary = self
            .amend_preview()
            .map(|p| {
                format!(
                    "{}: {} · {}: {} · {}: {}",
                    lang.tr("Files", "Файлы"),
                    p.changed_paths.len(),
                    lang.tr("Pushed", "Опубликован"),
                    p.pushed_to_refs.len(),
                    lang.tr("Children", "Дочерние"),
                    p.affected_children.len()
                )
            })
            .unwrap_or_default();
        Paragraph::new(format!(
            "[{}] {} (Alt+M)\n[ {} ({submit_key}) ]\n{}\n{}",
            if self.amend_enabled() { "x" } else { " " },
            lang.tr("Amend", "Дополнить последний"),
            if self.amend_enabled() {
                lang.tr("Amend", "Дополнить")
            } else {
                lang.tr("Commit", "Коммит")
            },
            clean_text(reason),
            summary
        ))
        .style(theme.accent())
        .render(areas[2], buf);
    }
    fn draw_overlay(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let (title, text) = match overlay {
            Overlay::HookOutput { output, .. } => {
                let output =
                    output
                        .strip_prefix("invalid `commit`: ")
                        .map_or(output.as_str(), |s| {
                            s.rsplit_once("; supply a valid value matching the documented contract")
                                .map_or(s, |(body, _)| body)
                        });
                (
                    l.tr("Commit hook output", "Вывод хука коммита"),
                    output
                        .lines()
                        .map(clean_text)
                        .collect::<Vec<_>>()
                        .join("\n")
                        + "\n\n"
                        + l.tr("[ Esc: Close ]", "[ Esc: Закрыть ]"),
                )
            }
            Overlay::DangerConfirm(c) => match &c.action {
                ConfirmAction::Rollback {
                    selection,
                    known_paths,
                } => (
                    l.tr("Confirm Rollback", "Подтвердите откат"),
                    Self::rollback_confirmation_text(selection, known_paths, l),
                ),
                ConfirmAction::Amend {
                    expected_amend: p, ..
                } => (
                    l.tr("Confirm Amend", "Подтвердите дополнение"),
                    format!(
                        "{}:\n{}\n{}:\n{}\n{}",
                        l.tr("Pushed refs", "Опубликованные ссылки"),
                        p.pushed_to_refs
                            .iter()
                            .map(|s| clean_text(s))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        l.tr("Affected children", "Затронутые дочерние ветки"),
                        p.affected_children
                            .iter()
                            .map(|s| clean_text(s))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        l.tr(
                            "[ Confirm (Enter) ]  [ Cancel (Esc) ]",
                            "[ Подтвердить (Enter) ]  [ Отмена (Esc) ]"
                        )
                    ),
                ),
                ConfirmAction::Undo { op_id, summary } => (
                    l.tr("Confirm Undo", "Подтвердите отмену"),
                    format!(
                        "{}\n{}\n{}",
                        clean_text(op_id),
                        clean_text(summary),
                        l.tr(
                            "[ Undo (Enter) ]  [ Cancel (Esc) ]",
                            "[ Отменить (Enter) ]  [ Назад (Esc) ]"
                        )
                    ),
                ),
            },
            Overlay::History(index) => (
                l.tr("Message History", "История сообщений"),
                self.history()
                    .iter()
                    .enumerate()
                    .skip(index.saturating_sub(area.height.saturating_sub(3) as usize))
                    .map(|(i, m)| {
                        format!("{} {}", if i == *index { ">" } else { " " }, clean_text(m))
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Overlay::Filter => (
                l.tr("Filter", "Фильтр"),
                format!("{}|\nEsc: {}", self.filter, l.tr("Clear", "Очистить")),
            ),
            Overlay::New(text) => (
                l.tr("New changelist", "Новый список изменений"),
                format!("{text}|\n[ {} ]", l.tr("Create", "Создать")),
            ),
            Overlay::Rename(_, text) => (
                l.tr("Rename changelist", "Переименовать список"),
                format!("{text}|\n[ {} ]", l.tr("Rename", "Переименовать")),
            ),
            Overlay::Properties(text) => (l.tr("Properties", "Свойства"), clean_text(text)),
            Overlay::Move(index, _) => (
                l.tr("Move to changelist", "Перенести в список"),
                self.snapshot
                    .as_ref()
                    .map(|s| {
                        s.lists
                            .lists
                            .iter()
                            .enumerate()
                            .map(|(i, c)| {
                                format!(
                                    "{} {}",
                                    if i == *index { ">" } else { " " },
                                    if c.id == DEFAULT_CHANGELIST_ID {
                                        l.tr("Changes", "Изменения")
                                    } else {
                                        &c.name
                                    }
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                            + &format!("\n[ {} ]", l.tr("Move", "Перенести"))
                    })
                    .unwrap_or_default(),
            ),
            Overlay::Menu(index) => (
                l.tr("Context actions", "Действия"),
                [
                    l.tr("New changelist", "Новый список"),
                    l.tr("Rename changelist", "Переименовать список"),
                    l.tr("Delete changelist", "Удалить список"),
                    l.tr("Set active changelist", "Сделать активным"),
                    l.tr("Move file to changelist", "Перенести файл в список"),
                    l.tr("Continue conflict operation", "Продолжить операцию"),
                    l.tr("Abort conflict operation", "Прервать операцию"),
                    l.tr("Refresh", "Обновить"),
                    l.tr("Add to .gitignore", "Добавить в .gitignore"),
                    l.tr("Add to .git/info/exclude", "Добавить в .git/info/exclude"),
                ]
                .iter()
                .enumerate()
                .filter(|(i, _)| self.menu_indices().contains(i))
                .map(|(i, text)| format!("{} {text}", if i == *index { ">" } else { " " }))
                .collect::<Vec<_>>()
                .join("\n"),
            ),
        };
        let width = (area.width.saturating_mul(78) / 100)
            .max(area.width.min(44))
            .min(88);
        let wrapped_lines: usize = text
            .lines()
            .map(|line| {
                Line::raw(line)
                    .width()
                    .max(1)
                    .div_ceil(width.saturating_sub(2).max(1) as usize)
            })
            .sum();
        let height = wrapped_lines.saturating_add(4).min(u16::MAX as usize) as u16;
        let height = height
            .min(area.height.saturating_sub(2).max(5))
            .min(area.height);
        let modal = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        ratatui_widgets::clear::Clear.render(modal, buf);
        let block = Block::bordered()
            .title(title)
            .style(theme.panel())
            .border_style(if matches!(overlay, Overlay::DangerConfirm(_)) {
                theme.danger()
            } else {
                theme.accent()
            });
        let inner = block.inner(modal);
        block.render(modal, buf);
        let scroll = match overlay {
            Overlay::HookOutput { scroll, .. } => *scroll,
            _ => 0,
        };
        Paragraph::new(text)
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false })
            .render(inner, buf);
    }
}
pub(super) fn cells(text: &str, width: u16) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        if Line::raw(&next).width() > width as usize {
            break;
        }
        out = next;
    }
    out
}
pub(super) fn clean_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

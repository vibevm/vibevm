//! Rendering and tree projection use the controller's accepted snapshot only.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::changes::plural_files_for;
use super::{CommitFocus, CommitScreenState, Overlay};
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
use vibe_wt::git_client::{ChangeKind, DEFAULT_CHANGELIST_ID, DiffLineKind};
pub(super) struct Row {
    pub key: String,
    pub label: String,
    pub depth: usize,
    pub path: Option<String>,
    pub list: Option<String>,
    pub paths: Vec<String>,
    pub category: u8,
}
pub(super) fn status(kind: ChangeKind, l: UiLang) -> &'static str {
    match kind {
        ChangeKind::Staged => l.tr("staged", "в индексе"),
        ChangeKind::Added => l.tr("added", "добавлен"),
        ChangeKind::Deleted => l.tr("deleted", "удалён"),
        ChangeKind::Renamed => l.tr("renamed", "переименован"),
        ChangeKind::Untracked => l.tr("untracked", "неотслеживаемый"),
        _ => l.tr("modified", "изменён"),
    }
}
impl CommitScreenState {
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
        let ascii = theme.tier() == Tier::T0;
        let mut context = lang.tr("Loading…", "Загрузка…").to_owned();
        if let Some(s) = &self.snapshot {
            context = format!(
                "{} : {}",
                clean_text(s.context_place_label()),
                clean_text(s.repo.branch.as_deref().unwrap_or("HEAD"))
            );
            if let Some(target) = &s.merge_target {
                context += &format!(
                    " {} {}",
                    if ascii { "->" } else { "→" },
                    clean_text(target.strip_prefix("refs/heads/").unwrap_or(target))
                );
            }
            if let Some((a, b)) = s.target_counts {
                context += &if ascii {
                    format!(" +{a} -{b}")
                } else {
                    format!(" ↑{a} ↓{b}")
                };
            }
            if let Some(r) = &s.remote {
                context += &if ascii {
                    format!(
                        " {} +{} -{}",
                        lang.tr("remote", "сервер"),
                        r.ahead,
                        r.behind
                    )
                } else {
                    format!(" ☁ ↑{} ↓{}", r.ahead, r.behind)
                };
            }
        }
        Paragraph::new(cells(&context, areas[0].width))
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
                    "Space: check · Ctrl+K: message · g: group · F2: menu · F4: files",
                    "Space: выбрать · Ctrl+K: сообщение · g: группы · F2: меню · F4: файлы"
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
            .constraints([C::Min(6), C::Length(6), C::Length(2)])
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
        let start = self
            .cursor
            .saturating_sub(inner.height.saturating_sub(1) as usize);
        for (y, (i, row)) in rows
            .iter()
            .enumerate()
            .skip(start)
            .take(inner.height as usize)
            .enumerate()
        {
            let selected = row
                .paths
                .iter()
                .filter(|p| self.selection.is_selected(p))
                .count();
            let check = if row.category == 5 {
                "   "
            } else if selected == 0 {
                "[ ]"
            } else if selected == row.paths.len() {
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
            let mark = if row.path.is_some() {
                " "
            } else if self.collapsed.contains(&row.key) {
                ">"
            } else {
                "v"
            };
            let active = self
                .snapshot
                .as_ref()
                .is_some_and(|s| row.list.as_ref() == Some(&s.lists.active_id))
                && row.depth == 0;
            let count = if row.category == 5 {
                format!(
                    "({})",
                    self.snapshot.as_ref().map_or(0, |s| s.shelves.len())
                )
            } else if row.category == 4 {
                format!("({})", row.paths.len())
            } else if row.path.is_none() {
                plural_files_for(row.paths.len(), lang)
            } else {
                String::new()
            };
            let partly_staged = self.snapshot.as_ref().is_some_and(|s| {
                s.repo
                    .changes
                    .entries
                    .iter()
                    .any(|e| row.path.as_ref() == Some(&e.rel_path) && e.staged_outside_vwt)
            });
            let tag = if partly_staged {
                lang.tr(" · partly staged", " · часть в индексе")
            } else {
                ""
            };
            let label = format!(
                "{}{} {} {}{}{tag} {}",
                "  ".repeat(row.depth),
                check,
                mark,
                if active { "* " } else { "" },
                clean_text(label),
                count
            );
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
        Paragraph::new(format!(
            "[ {} ({submit_key}) ]\n{}",
            lang.tr("Commit", "Коммит"),
            clean_text(reason)
        ))
        .style(theme.accent())
        .render(areas[2], buf);
    }
    fn draw_diff(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang, narrow: bool) {
        let mut title = lang.tr("Diff", "Различия").to_owned();
        if let Some(diff) = &self.diff {
            title += &format!(" · {}", clean_text(&diff.rel_path));
        }
        if narrow {
            title += lang.tr(" · Tab: switch slot", " · Tab: сменить слот");
        }
        let block =
            Block::bordered()
                .title(title)
                .border_style(if self.focus == CommitFocus::Diff {
                    theme.accent()
                } else {
                    theme.border()
                });
        let inner = block.inner(area);
        block.render(area, buf);
        let mm = self.snapshot.as_ref().is_some_and(|s| {
            s.repo
                .changes
                .entries
                .iter()
                .any(|e| Some(&e.rel_path) == self.diff_path.as_ref() && e.staged_outside_vwt)
        });
        let warning = lang.tr("Partly staged outside vwt. Committing a selection resets what was staged; your files are not changed.", "Часть изменений проиндексирована вне vwt. Коммит выбранного сбросит прежнюю индексацию; файлы на диске не изменятся.");
        let warning_height = if mm {
            (Line::raw(warning).width() as u16 / inner.width.max(1) + 2).min(inner.height)
        } else {
            0
        };
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([C::Length(warning_height), C::Min(0)])
            .split(inner);
        if mm {
            Paragraph::new(warning)
                .wrap(Wrap { trim: false })
                .style(theme.warning())
                .render(areas[0], buf);
        }
        let mut lines = vec![];
        if let Some(diff) = &self.diff {
            if diff.is_secret_masked {
                lines.push(Line::raw(
                    lang.tr("Secret masked · r: reveal", "Секрет скрыт · r: показать"),
                ));
            }
            if diff.is_binary {
                lines.push(Line::raw(lang.tr("Binary file", "Двоичный файл")));
            }
            if !diff.is_secret_masked {
                for hunk in &diff.hunks {
                    let header = match hunk.header.as_str() {
                        "Worktree" => lang.tr("Worktree", "Рабочее дерево"),
                        "Submodule" => lang.tr("Submodule", "Подмодуль"),
                        other => other,
                    };
                    lines.push(Line::styled(clean_text(header), theme.dim()));
                    for line in &hunk.lines {
                        let text = clean_text(&line.text);
                        lines.push(Line::styled(
                            text,
                            match line.kind {
                                DiffLineKind::Added => theme.success(),
                                DiffLineKind::Removed => theme.danger(),
                                _ => theme.text(),
                            },
                        ));
                    }
                }
            }
        } else {
            lines.push(Line::raw(lang.tr("Select a file", "Выберите файл")));
        }
        Paragraph::new(lines)
            .scroll((self.diff_scroll, 0))
            .render(areas[1], buf);
    }
    fn draw_overlay(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let (title, text) = match overlay {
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
                ]
                .iter()
                .enumerate()
                .filter(|(i, _)| !matches!(i, 5 | 6) || self.conflict_active())
                .map(|(i, text)| format!("{} {text}", if i == *index { ">" } else { " " }))
                .collect::<Vec<_>>()
                .join("\n"),
            ),
        };
        let block = Block::bordered()
            .title(title)
            .style(theme.panel())
            .border_style(theme.accent());
        let inner = block.inner(area);
        block.render(area, buf);
        Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .render(inner, buf);
    }
}
fn cells(text: &str, width: u16) -> String {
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

fn clean_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

//! In-memory modal presentation and event dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect, text::Span, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use ratatui_widgets::{
    block::Block,
    paragraph::{Paragraph, Wrap},
};
fn short_ref(s: &str) -> String {
    clean_text(
        s.strip_prefix("refs/heads/")
            .or_else(|| s.strip_prefix("refs/remotes/"))
            .unwrap_or(s),
    )
}
fn menu_labels(l: UiLang) -> [&'static str; 17] {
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
        l.tr("Shelve selected changes", "Отложить выбранное"),
        l.tr("Unshelve", "Вернуть с полки"),
        l.tr("Unshelve (keep copy)", "Вернуть с полки (сохранить копию)"),
        l.tr("Delete shelf", "Удалить полку"),
        l.tr("Apply stash", "Применить stash"),
        l.tr("Pop stash", "Извлечь stash"),
        l.tr("Drop stash", "Удалить stash"),
    ]
}
pub(super) fn hook_name(error: &str) -> &str {
    ["prepare-commit-msg", "commit-msg", "pre-commit"]
        .into_iter()
        .find(|name| error.contains(name))
        .unwrap_or(if error.contains("commit hook failed") {
            "pre-commit"
        } else {
            "commit"
        })
}
pub(super) fn hook_output(error: &str) -> String {
    let body = error.strip_prefix("invalid `commit`: ").unwrap_or(error);
    let body = body.split("; supply a valid value").next().unwrap_or(body);
    let body = body
        .trim_start()
        .strip_prefix("commit hook failed:")
        .unwrap_or(body);
    body.trim()
        .lines()
        .map(clean_text)
        .collect::<Vec<_>>()
        .join("\n")
}
pub(super) fn hook_failure_status(name: &str, lang: UiLang) -> String {
    lang.tr(
        "Commit was not created: the @ hook failed. Your selection and message are kept.",
        "Коммит не создан: не прошёл хук @. Выбор и сообщение сохранены.",
    )
    .replace('@', name)
}
pub(super) fn modal_rect(area: Rect, text: &str) -> Rect {
    let width = (area.width.saturating_mul(78) / 100)
        .max(area.width.min(44))
        .min(88);
    let columns = width.saturating_sub(2).max(1) as usize;
    let lines: usize = text
        .lines()
        .map(|s| Line::raw(s).width().max(1).div_ceil(columns))
        .sum();
    let height = (lines.saturating_add(4).min(u16::MAX as usize) as u16)
        .min(area.height.saturating_sub(2).max(5))
        .min(area.height);
    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height - height) / 2;
    Rect::new(x, y, width, height)
}
pub(super) struct Confirmation {
    pub root: PathBuf,
    pub generation: u64,
    pub confirm_focused: bool,
    pub action: ConfirmAction,
}
pub(super) type ConfirmAction = DangerAction;
pub(super) enum DangerAction {
    Abort,
    DeleteShelf {
        shelf_id: String,
    },
    DropStash {
        index: usize,
    },
    Rollback {
        selection: SelectionSet,
        known_paths: Vec<String>,
    },
    Amend {
        req_id: u64,
        selection: SelectionSet,
        known_paths: Vec<String>,
        message: String,
        expected_amend: AmendPreview,
    },
    Undo {
        op_id: String,
        summary: String,
    },
}
impl CommitScreenState {
    pub(super) fn status_notice(&self, fallback: &str, lang: UiLang) -> String {
        if fallback.starts_with("Commit was not created: the ") {
            hook_failure_status(hook_name(fallback), lang)
        } else {
            fallback.into()
        }
    }
    #[rustfmt::skip] // Keep bilingual presentation expressions together.
    fn danger_text(&self, c: &Confirmation, l: UiLang) -> (&'static str, &'static str, String) {
        let (action, button, text) = match &c.action {
            DangerAction::Abort => (
                self.abort_label(l), l.tr("Abort operation", "Прервать операцию"),
                vec![l.tr("Changes from the in-progress operation will be discarded.", "Изменения незавершённой операции будут отброшены.").into()],
            ),
            DangerAction::DeleteShelf { .. } => (
                l.tr("Delete shelf", "Удалить полку"), l.tr("Delete shelf", "Удалить полку"),
                vec![l.tr("The saved shelf will be deleted.", "Сохранённая полка будет удалена.").into()],
            ),
            DangerAction::DropStash { index } => (
                l.tr("Drop stash", "Удалить stash"), l.tr("Drop stash", "Удалить stash"),
                vec![format!("stash@{{{index}}}"), l.tr("A backup ref is kept.", "Резервная ссылка сохраняется.").into()],
            ),
            ConfirmAction::Rollback { selection, known_paths } => {
                let paths = selection.resolve_selected_paths(known_paths);
                let count = super::super::changes::plural_files_for(paths.len(), l);
                let mut lines = vec![format!("{} {count}?", l.tr("Roll back", "Откатить"))];
                for p in paths {
                    let mut line = clean_text(p);
                    if let (Some(sel),Some(raw)) = (selection.hunk_selections().get(p).filter(|s| !s.is_empty()), self.raw_hunks.get(p)) {
                        line.push_str(&format!(" ({} {} {} {})", sel.len(), l.tr("of", "из"), raw.len(), l.tr("hunks", "фрагментов")));
                    }
                    lines.push(line);
                }
                lines.push(l.tr("Reversible via Ctrl+Z / vwt undo", "Обратимо через Ctrl+Z / vwt undo").into());
                (l.tr("Rollback changes", "Откат изменений"), l.tr("Roll back", "Откатить"), lines)
            }
            ConfirmAction::Undo { op_id, summary } => (
                l.tr("Undo operation", "Отмена операции"),
                l.tr("Undo", "Отменить"),
                vec![clean_text(op_id), clean_text(summary)],
            ),
            ConfirmAction::Amend { expected_amend: p, .. } => {
                let branch = self.snapshot.as_ref().and_then(|s| s.repo.branch.as_deref());
                let question = match branch {
                    Some(b) => l
                        .tr("Amend the last commit of @?", "Дополнить последний коммит ветки @?")
                        .replace('@', &short_ref(b)),
                    None => l.tr("Amend the last commit?", "Дополнить последний коммит?").into(),
                };
                let mut lines = vec![question];
                let pushed = l.tr(
                    "• This commit is already on @. After amending you will need a force push.",
                    "• Этот коммит уже на @. После правки потребуется принудительная отправка.",
                );
                lines.extend(p.pushed_to_refs.iter().map(|r| pushed.replace('@', &short_ref(r))));
                let child = l.tr(
                    "• Branch @ is based on it and will need alignment.",
                    "• Ветка @ основана на нём и потребует выравнивания.",
                );
                lines.extend(p.affected_children.iter().map(|r| child.replace('@', &short_ref(r))));
                lines.push(
                    l.tr(
                        "A backup ref is kept. Ctrl+Z restores the commit.",
                        "Резервная ссылка сохранена. Ctrl+Z вернёт коммит.",
                    )
                    .into(),
                );
                let action = l.tr("Amend commit", "Дополнить коммит");
                (action, action, lines)
            }
        };
        (action, button, text.join("\n"))
    }
    #[rustfmt::skip] // Keep bilingual presentation expressions together.
    pub(super) fn draw_overlay(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let (title, text) = match overlay {
            Overlay::ConflictResolver(modal) => { modal.draw(area, buf, theme, l); return; }
            Overlay::ShelveTitle(text) => (
                l.tr("Shelf title (optional)", "Название полки (необязательно)").into(),
                format!("{}|\n[ {} ]", clean_text(text), l.tr("Shelve", "Отложить")),
            ),
            Overlay::HookOutput { title, output, .. } => (
                if matches!(l, UiLang::Ru) {
                    format!("Хук {title} не пройден")
                } else {
                    format!("{title} hook failed")
                },
                format!("{}\n\n{}", hook_output(output), l.tr("[ Close ]", "[ Закрыть ]")),
            ),
            Overlay::DangerConfirm(c) => {
                let (action, _, text) = self.danger_text(c, l);
                (format!("{} · {action}", l.tr("DANGER ZONE", "ОПАСНАЯ ЗОНА")), text)
            }
            Overlay::History(index) => (
                l.tr("Message History", "История сообщений").into(),
                numbered(
                    self.history().into_iter().enumerate(),
                    *index,
                    index.saturating_sub(area.height.saturating_sub(3) as usize),
                ),
            ),
            Overlay::Filter => (
                l.tr("Filter", "Фильтр").into(),
                format!("{}|\nEsc: {}", self.filter, l.tr("Clear", "Очистить")),
            ),
            Overlay::New(text) => (
                l.tr("New changelist", "Новый список изменений").into(),
                format!("{text}|\n[ {} ]", l.tr("Create", "Создать")),
            ),
            Overlay::Rename(_, text) => (
                l.tr("Rename changelist", "Переименовать список").into(),
                format!("{text}|\n[ {} ]", l.tr("Rename", "Переименовать")),
            ),
            Overlay::Properties(text) => (l.tr("Properties", "Свойства").into(), clean_text(text)),
            Overlay::Move(index, _) => {
                let lists = self
                    .snapshot
                    .as_ref()
                    .map(|s| {
                        s.lists
                            .lists
                            .iter()
                            .map(|c| {
                                if c.id == DEFAULT_CHANGELIST_ID {
                                    l.tr("Changes", "Изменения").into()
                                } else {
                                    c.name.clone()
                                }
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                (
                    l.tr("Move to changelist", "Перенести в список").into(),
                    numbered(lists.into_iter().enumerate(), *index, 0) + &format!("\n[ {} ]", l.tr("Move", "Перенести")),
                )
            }
            Overlay::Menu(index) => (
                l.tr("Context actions", "Действия").into(),
                numbered(
                    menu_labels(l)
                        .into_iter()
                        .enumerate()
                        .filter(|(i, _)| self.menu_indices().contains(i)),
                    *index,
                    0,
                ),
            ),
        };
        let modal = modal_rect(area, &text);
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
        let scroll = if let Overlay::HookOutput { scroll, .. } = overlay {
            *scroll
        } else {
            0
        };
        let danger = matches!(overlay, Overlay::DangerConfirm(_));
        let body = Rect::new(inner.x, inner.y, inner.width, inner.height.saturating_sub(u16::from(danger)));
        Paragraph::new(text)
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false })
            .render(body, buf);
        if let Overlay::DangerConfirm(c) = overlay {
            let (_, action, _) = self.danger_text(c, l);
            let focused = theme.row_selection();
            let cancel = if c.confirm_focused { theme.text() } else { focused };
            let accept = if c.confirm_focused { focused } else { theme.danger() };
            let buttons = Line::from(vec![
                Span::styled(format!("[ {} ]", l.tr("Cancel", "Отмена")), cancel),
                Span::raw("  "),
                Span::styled(format!("[ {action} ]"), accept),
            ]);
            if inner.height > 0 {
                Paragraph::new(buttons).render(Rect::new(inner.x, inner.bottom() - 1, inner.width, 1), buf);
            }
        }
    }
    pub(super) fn overlay_key(&mut self, key: KeyEvent, selector: bool, lang: UiLang) {
        if self.conflict_resolver_open() {
            self.resolver_key(key, selector, lang);
            return;
        }
        if key.modifiers != M::NONE
            && !(key.modifiers == M::SHIFT && matches!(key.code, K::Char(_) | K::BackTab))
        {
            return;
        }
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };
        if key.code == K::Esc && key.modifiers == M::NONE {
            if matches!(overlay, Overlay::Filter) {
                self.filter.clear();
            }
            return;
        }
        if let Overlay::DangerConfirm(ref mut c) = overlay {
            match key.code {
                K::Enter => {
                    if c.confirm_focused {
                        if let Overlay::DangerConfirm(c) = overlay {
                            self.confirm(c, selector, lang);
                        }
                    }
                    return;
                }
                K::Right | K::Tab | K::Char('l') => c.confirm_focused = true,
                K::Left | K::BackTab | K::Char('h') => c.confirm_focused = false,
                _ => {}
            }
            self.overlay = Some(overlay);
            return;
        }
        match &mut overlay {
            Overlay::DangerConfirm(_) | Overlay::ConflictResolver(_) => unreachable!(),
            Overlay::HookOutput { scroll, output, .. } => match key.code {
                K::Enter => return,
                K::Up => *scroll = scroll.saturating_sub(1),
                K::Down => {
                    let end = output
                        .lines()
                        .count()
                        .saturating_sub(1)
                        .min(u16::MAX as usize);
                    *scroll = scroll.saturating_add(1).min(end as u16);
                }
                _ => {}
            },
            Overlay::History(index) => {
                let messages = self.history();
                match key.code {
                    K::Up => *index = index.saturating_sub(1),
                    K::Down => *index = (*index + 1).min(messages.len().saturating_sub(1)),
                    K::Enter => {
                        if let Some(message) = messages.get(*index) {
                            self.message.insert(message);
                            self.focus = CommitFocus::Message;
                        }
                        return;
                    }
                    _ => {}
                }
            }
            Overlay::Filter | Overlay::New(_) | Overlay::Rename(_, _) | Overlay::ShelveTitle(_)
                if key.code != K::Enter =>
            {
                let text = match &mut overlay {
                    Overlay::Filter => &mut self.filter,
                    Overlay::New(s) | Overlay::Rename(_, s) | Overlay::ShelveTitle(s) => s,
                    _ => unreachable!(),
                };
                match key.code {
                    K::Char(c) => text.push(c),
                    K::Backspace => {
                        text.pop();
                    }
                    _ => {}
                }
            }
            Overlay::ShelveTitle(text) => {
                self.shelve_title(text.clone(), selector, lang);
                return;
            }
            Overlay::Filter => return,
            Overlay::New(text) => {
                self.mutate(Mutation::Create(text.clone()), selector, lang);
                return;
            }
            Overlay::Rename(id, text) => {
                self.mutate(Mutation::Rename(id.clone(), text.clone()), selector, lang);
                return;
            }
            Overlay::Move(index, path) => {
                let lists = self.snapshot.as_ref().map(|s| &s.lists.lists);
                let count = lists.map_or(0, Vec::len);
                if key.code == K::Down {
                    *index = (*index + 1).min(count.saturating_sub(1));
                }
                if key.code == K::Up {
                    *index = index.saturating_sub(1);
                }
                if key.code == K::Enter {
                    if let Some(list) = lists.and_then(|l| l.get(*index)) {
                        self.mutate(
                            Mutation::Move(list.id.clone(), path.clone()),
                            selector,
                            lang,
                        );
                    }
                    return;
                }
            }
            Overlay::Menu(index) => {
                let indices = self.menu_indices();
                let at = indices.iter().position(|i| i == index).unwrap_or(0);
                if key.code == K::Down {
                    *index = indices[(at + 1).min(indices.len() - 1)];
                }
                if key.code == K::Up {
                    *index = indices[at.saturating_sub(1)];
                }
                if key.code == K::Enter {
                    if *index != 7 && self.refuse_mutation(selector, lang) {
                        return;
                    }
                    self.activate_menu(*index, &indices, selector, lang);
                    return;
                }
            }
            Overlay::Properties(_) => {
                if key.code == K::Enter {
                    return;
                }
            }
        }
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
        self.overlay = Some(overlay);
        self.request_diff(false);
    }
}

fn numbered<T: AsRef<str>>(
    items: impl Iterator<Item = (usize, T)>,
    selected: usize,
    skip: usize,
) -> String {
    let mut lines = vec![];
    for (i, s) in items.skip(skip) {
        let mark = if i == selected { ">" } else { " " };
        lines.push(format!("{mark} {}", clean_text(s.as_ref())));
    }
    lines.join("\n")
}

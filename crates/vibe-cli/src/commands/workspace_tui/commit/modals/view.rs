#![deny(unsafe_code)]
use super::super::render::hint_entries;
use super::*;
use crate::commands::tree::tui::ui::system::{
    form::FormField,
    hint_bar::HintBar,
    modal::{
        ListRow, MenuItem, Modal, ModalBlock as BlockContent, ModalButton, ModalKind, ModalSpec,
    },
};
use ratatui_core::layout::Position;

pub(in crate::commands::workspace_tui::commit) fn button(
    label: &str,
    destructive: bool,
    enabled: bool,
) -> ModalButton<'_> {
    ModalButton {
        label,
        destructive,
        enabled,
    }
}

impl Overlay {
    pub(super) fn missing_name(&self) -> bool {
        matches!(self, Self::New(s)|Self::Rename(_,s)|Self::RenameShelf{input:s,..} if s.trim().is_empty())
    }
}
impl CommitScreenState {
    pub(in crate::commands::workspace_tui::commit) fn draw_overlay(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        l: UiLang,
    ) {
        let Some(overlay) = &self.overlay else { return };
        let mut hits = self.modal_layout.borrow_mut();
        *hits = None;
        match overlay {
            Overlay::PushPreview(m) => {
                *hits = Some(m.draw(area, buf, theme, l));
                return;
            }
            Overlay::ConflictResolver(m) => {
                return m.draw_mapped(area, buf, theme, l, |h| self.resolver_hint(h));
            }
            _ => {}
        }
        let recovery;
        let title;
        let body;
        let mut labels: Vec<String>;
        let comment;
        let mut spec = ModalSpec {
            kind: ModalKind::Message,
            title: "",
            blocks: vec![],
            buttons: vec![button(l.tr("Close", "Закрыть"), false, true)],
            focused_button: 0,
            max_width: 104,
            max_height: u16::MAX,
            hint_entries: hint_entries(l.tr("Enter, Esc: close", "Enter, Esc: закрыть")),
        };
        let cancel = button(l.tr("Cancel", "Отмена"), false, true);
        let mut scroll = 0;
        match overlay {
            Overlay::ConflictResolver(_) | Overlay::PushPreview(_) => unreachable!(),
            Overlay::DangerConfirm(c) => {
                let (action, verb, text) = self.danger_text(c, l);
                let switch = matches!(c.action, DangerAction::Switch(_));
                title = if switch {
                    action.to_string()
                } else {
                    format!("{} · {action}", l.tr("DANGER ZONE", "ОПАСНАЯ ЗОНА"))
                };
                body = if theme.tier().uses_ascii_frames() {
                    text.replace(['“', '”'], "\"")
                } else {
                    text
                };
                spec.kind = if switch {
                    ModalKind::Confirm
                } else {
                    ModalKind::Danger
                };
                spec.title = &title;
                spec.blocks = vec![BlockContent::Paragraph(&body)];
                spec.buttons = vec![cancel, button(verb, !switch, true)];
                spec.focused_button = c.confirm_focused as usize;
                spec.hint_entries = hint_entries(match (switch, c.confirm_focused) {
                    (true, true) => l.tr(
                        "Left/Right: choose · Enter: switch · Esc: cancel",
                        "←/→: выбор · Enter: переключить · Esc: отмена",
                    ),
                    (true, false) => l.tr(
                        "Left/Right: choose · Enter: cancel · Esc: cancel",
                        "←/→: выбор · Enter: отмена · Esc: отмена",
                    ),
                    _ => l.tr(
                        "Left/Right: choose · Enter: confirm · Esc: cancel",
                        "←/→: выбор · Enter: подтвердить · Esc: отмена",
                    ),
                });
            }
            Overlay::IndexRefusal(error, offset) => {
                spec.title = l.tr("Index unchanged", "Индекс не изменён");
                body = if let Some(path) = error.strip_prefix("index.lock: ") {
                    use crate::commands::tree::tui::ui::system::wrap::truncate_head;
                    let path = Path::new(path);
                    let path = self
                        .root
                        .as_ref()
                        .and_then(|root| path.strip_prefix(root).ok())
                        .unwrap_or(path);
                    let path = path.to_string_lossy();
                    let budget = (area.width as usize).saturating_sub(30).min(60);
                    let path = if Line::raw(path.as_ref()).width() > budget && budget >= 20 {
                        let prefix = super::super::render::cells(&path, (budget / 3) as u16);
                        format!(
                            "{prefix}{}",
                            truncate_head(&path, budget - Line::raw(&prefix).width(), theme.tier())
                        )
                    } else {
                        truncate_head(&path, budget, theme.tier())
                    };
                    format!("{}\n{}: {path}\n{}",
                        l.tr("Git index is locked by another git process.","Индекс занят другим процессом git."),
                        l.tr("Lock file", "Файл блокировки"),
                        l.tr("Wait for it to finish; if no git process is running, remove the stale lock file.","Подождите завершения; если процесса git нет, удалите старый файл блокировки."))
                } else {
                    format!(
                        "{}\n{}\n{error}\n{}",
                        l.tr(
                            "Commit not created. Index unchanged.",
                            "Коммит не создан. Индекс не изменён."
                        ),
                        l.tr(
                            "Staged edit and selected edit overlap:",
                            "Пересеклись правка в индексе и выбранная для коммита:"
                        ),
                        l.tr(
                            "Unstage the hunk or adjust marked selection.",
                            "Снимите кусок с индекса или измените отбор."
                        )
                    )
                };
                spec.blocks = vec![BlockContent::Warning(&body)];
                spec.buttons = vec![button(l.tr("OK", "Понятно"), false, true)];
                scroll = *offset;
            }
            Overlay::RevertError(error) => {
                recovery = diff_data::recovery(error, l);
                spec.title = l.tr("Revert cancelled", "Откат отменён");
                spec.blocks = vec![
                    BlockContent::Paragraph(l.tr("What: File unchanged.", "Что: файл не изменён.")),
                    BlockContent::Warning(&recovery.reason),
                    BlockContent::Paragraph(recovery.fix),
                ];
            }
            Overlay::HookOutput {
                title: name,
                output,
                scroll: offset,
            } => {
                let name = hook_name(name);
                title = match l {
                    UiLang::En => format!("{name} hook failed"),
                    UiLang::Ru => format!("Хук {name} не пройден"),
                };
                spec.title = &title;
                if self.notice.as_deref() == Some(&commit_hook_no_push_status(name, UiLang::En)) {
                    spec.blocks.push(BlockContent::Warning(l.tr(
                        "Neither commit nor push ran.",
                        "Коммит и отправка не выполнены.",
                    )));
                }
                body = hook_output(output);
                spec.blocks.push(BlockContent::Paragraph(&body));
                scroll = *offset as usize;
                spec.hint_entries = hint_entries(l.tr(
                    "Up/Down: scroll · Esc: close",
                    "↑/↓: прокрутка · Esc: закрыть",
                ));
            }
            Overlay::Properties(text) => {
                body = clean_text(text);
                spec.title = l.tr("Properties", "Свойства");
                spec.blocks.push(BlockContent::Paragraph(&body));
            }
            Overlay::Menu(index) => {
                spec.title = l.tr("Context actions", "Действия");
                spec.kind = ModalKind::Menu;
                spec.buttons.clear();
                let indices = self.menu_indices();
                labels = indices
                    .iter()
                    .map(|&i| {
                        self.menu_label(
                            i,
                            match i {
                                5 if self.interactive().is_some() => self.progress_label(l),
                                6 => self.abort_label(l),
                                _ => menu_labels(l)[i],
                            },
                        )
                    })
                    .collect();
                spec.blocks.push(BlockContent::MenuItems(
                    indices
                        .iter()
                        .zip(&labels)
                        .map(|(&i, text)| {
                            let (label, key) = text.split_once("  ").unwrap_or((text, ""));
                            MenuItem {
                                label,
                                key,
                                group: None,
                                danger: matches!(i, 2 | 6 | 13 | 16),
                                active: i == *index,
                            }
                        })
                        .collect(),
                ));
                spec.hint_entries = hint_entries(l.tr(
                    "Up/Down: select · Enter: run · Esc: close",
                    "↑/↓: выбор · Enter: выполнить · Esc: закрыть",
                ));
            }
            Overlay::CreateMove(f, _) => {
                spec.kind = ModalKind::Form;
                spec.title = l.tr("Create new changelist…", "Создать новый список…");
                body = clean_text(&f.name);
                comment = clean_text(&f.comment);
                spec.blocks.push(BlockContent::Fields(vec![
                    FormField {
                        label: l.tr("Name", "Название"),
                        value: &body,
                        placeholder: l.tr("Enter a name", "Введите название"),
                        caption: f.error(l),
                        focused: !f.editing_comment,
                        enabled: true,
                    },
                    FormField {
                        label: l.tr("Comment", "Комментарий"),
                        value: &comment,
                        placeholder: l.tr("Optional", "Необязательно"),
                        caption: None,
                        focused: f.editing_comment,
                        enabled: true,
                    },
                ]));
                spec.buttons = vec![
                    cancel,
                    button(
                        l.tr("Create and move", "Создать и перенести"),
                        false,
                        f.error(l).is_none(),
                    ),
                ];
                spec.focused_button = spec.buttons.len();
                spec.hint_entries = hint_entries(l.tr(
                    "Tab: field · Enter: move · Esc: cancel",
                    "Tab: поле · Enter: перенести · Esc: отмена",
                ));
            }
            Overlay::Move(index, _) | Overlay::History(index) => {
                let history = matches!(overlay, Overlay::History(_));
                spec.kind = ModalKind::List;
                if history {
                    spec.title = l.tr("Message History", "История сообщений");
                    labels = self.history().iter().map(|s| clean_text(s)).collect();
                } else {
                    spec.title = l.tr("Move to changelist", "Перенести в список");
                    let Overlay::Move(_, target) = overlay else {
                        unreachable!()
                    };
                    body = target.description(l);
                    spec.blocks.push(BlockContent::Paragraph(&body));
                    let rows = self.rows();
                    let owner = rows.get(self.cursor).and_then(|r| r.list.as_ref());
                    labels = self
                        .snapshot
                        .iter()
                        .flat_map(|s| &s.lists.lists)
                        .map(|c| {
                            let mut name = clean_text(c.display_name(l == UiLang::Ru));
                            if owner == Some(&c.id) {
                                name.push_str(l.tr(" (current)", " (текущий)"));
                            }
                            name
                        })
                        .collect();
                    labels.push(
                        l.tr("Create new changelist…", "Создать новый список…")
                            .into(),
                    );
                }
                spec.blocks.push(BlockContent::ListRows(
                    labels
                        .iter()
                        .enumerate()
                        .map(|(i, label)| ListRow {
                            label,
                            active: i == *index,
                        })
                        .collect(),
                ));
                spec.buttons = vec![
                    cancel,
                    button(
                        if history {
                            l.tr("Insert", "Вставить")
                        } else {
                            l.tr("Move", "Перенести")
                        },
                        false,
                        !labels.is_empty(),
                    ),
                ];
                if !history {
                    spec.focused_button = 1;
                }
                spec.hint_entries = hint_entries(if history {
                    l.tr(
                        "Up/Down: select · Enter: insert · Esc: close",
                        "↑/↓: выбрать · Enter: вставить · Esc: закрыть",
                    )
                } else if theme.tier() == Tier::T0 {
                    l.tr(
                        "Up/Down: choose · Enter: move · Esc: cancel",
                        "вверх/вниз: выбор · Enter: перенести · Esc: отмена",
                    )
                } else {
                    l.tr(
                        "Up/Down: select · Enter: move · Esc: cancel",
                        "↑/↓: выбор · Enter: перенести · Esc: отмена",
                    )
                });
                HintBar::gate_submit(&mut spec.hint_entries, "Enter", !labels.is_empty());
            }
            form => {
                let (heading, value, verb) = match form {
                    Overlay::New(s) => (
                        l.tr("New changelist", "Новый список изменений"),
                        s,
                        l.tr("Create list", "Создать список"),
                    ),
                    Overlay::Rename(_, s) => (
                        l.tr("Rename changelist", "Переименовать список"),
                        s,
                        l.tr("Rename list", "Переименовать список"),
                    ),
                    Overlay::RenameShelf { input, .. } => (
                        l.tr("Rename shelf", "Переименовать полку"),
                        input,
                        l.tr("Rename shelf", "Переименовать полку"),
                    ),
                    Overlay::ShelveTitle(s) => (
                        l.tr("Shelf title (optional)", "Название полки (необязательно)"),
                        s,
                        l.tr("Shelve changes", "Отложить изменения"),
                    ),
                    Overlay::Filter => (
                        l.tr("Filter", "Фильтр"),
                        &self.filter,
                        l.tr("Apply filter", "Применить фильтр"),
                    ),
                    _ => unreachable!(),
                };
                spec.kind = ModalKind::Form;
                spec.title = heading;
                let enabled = !form.missing_name();
                let filter = matches!(form, Overlay::Filter);
                body = clean_text(value);
                spec.blocks.push(BlockContent::Fields(vec![FormField {
                    label: if filter {
                        l.tr("Path", "Путь")
                    } else {
                        l.tr("Name", "Название")
                    },
                    value: &body,
                    placeholder: if filter {
                        l.tr("Part of a path", "Часть пути")
                    } else {
                        l.tr("Enter a name", "Введите название")
                    },
                    caption: (!enabled).then_some(l.tr("Name is required", "Укажите название")),
                    focused: true,
                    enabled: true,
                }]));
                spec.buttons = vec![cancel, button(verb, false, enabled)];
                // The text field owns focus; no button index is active.
                spec.focused_button = spec.buttons.len();
                spec.hint_entries = hint_entries(if filter {
                    l.tr(
                        "Enter: apply · Esc: clear",
                        "Enter: применить · Esc: очистить",
                    )
                } else {
                    l.tr(
                        "Enter: confirm · Esc: cancel",
                        "Enter: подтвердить · Esc: отмена",
                    )
                });
                HintBar::gate_submit(&mut spec.hint_entries, "Enter", enabled);
            }
        }
        if theme.tier() == Tier::T0 && matches!(overlay, Overlay::Move(..)) {
            let outer = Modal::measure(area, &spec, theme).outer;
            let clear = Rect::new(
                outer.x.saturating_sub(1),
                outer.y.saturating_sub(1),
                outer.width.saturating_add(2),
                outer.height.saturating_add(2),
            );
            for pos in clear.intersection(area).intersection(buf.area).positions() {
                buf[pos].reset();
            }
        }
        *hits = Some(Modal::paint_scrolled(area, &spec, scroll, theme, buf));
    }
    pub(in crate::commands::workspace_tui::commit) fn modal_click(
        &mut self,
        pos: Position,
        selector: bool,
        l: UiLang,
    ) {
        let Some(layout) = self.modal_layout.get_mut().take() else {
            return;
        };
        let key = if let Some(i) = layout.buttons.iter().position(|r| r.contains(pos)) {
            if i == 0 {
                K::Esc
            } else {
                if matches!(
                    self.overlay,
                    Some(Overlay::DangerConfirm(_) | Overlay::PushPreview(_))
                ) {
                    self.overlay_key(KeyEvent::new(K::Right, M::NONE), selector, l);
                }
                K::Enter
            }
        } else if let Some(&(i, _)) = layout.items.iter().find(|(_, r)| r.contains(pos)) {
            let indices = self.menu_indices();
            match &mut self.overlay {
                Some(Overlay::Menu(index)) => {
                    let Some(id) = indices.get(i) else { return };
                    *index = *id;
                }
                Some(Overlay::History(index) | Overlay::Move(index, _)) => *index = i,
                _ => return,
            }
            K::Enter
        } else {
            return;
        };
        self.overlay_key(KeyEvent::new(key, M::NONE), selector, l);
    }
}

#[test]
fn shelve_title_keeps_focus_off_both_buttons() {
    let mut state = CommitScreenState::default();
    state.overlay = Some(Overlay::ShelveTitle(String::new()));
    let theme = Theme::default();
    let area = Rect::new(0, 0, 120, 36);
    let mut buf = Buffer::empty(area);
    state.draw_overlay(area, &mut buf, &theme, UiLang::Ru);
    let layout = state.modal_layout.borrow();
    let buttons = &layout.as_ref().unwrap().buttons;
    assert_eq!(buttons.len(), 2);
    for (rect, label) in buttons.iter().zip(["[ Отмена ]", "[ Отложить изменения ]"])
    {
        let mut text = String::new();
        for x in rect.x..rect.right() {
            let cell = &buf[(x, rect.y)];
            assert_ne!(Some(cell.bg), theme.button_focused().bg);
            assert_eq!(Some(cell.fg), theme.button_default().fg);
            text.push_str(cell.symbol());
        }
        assert_eq!(text, label);
    }
}

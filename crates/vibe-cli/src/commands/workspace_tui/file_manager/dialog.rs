#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::Theme,
    ui::{
        hit_map::{HitMap, HitTarget},
        system::{
            form::FormField,
            hint_bar::HintEntry,
            modal::{Modal as Frame, *},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};

pub(super) fn spec(kind: ModalKind, title: &str) -> ModalSpec<'_> {
    ModalSpec {
        kind,
        title,
        blocks: vec![],
        buttons: vec![],
        focused_button: usize::MAX,
        max_width: 92,
        max_height: 26,
        hint_entries: vec![],
    }
}
pub(super) fn field<'a>(label: &'a str, value: &'a str, focused: bool) -> FormField<'a> {
    FormField {
        label,
        value,
        placeholder: "",
        caption: None,
        focused,
        enabled: true,
    }
}
pub(super) fn button(label: &str) -> ModalButton<'_> {
    ModalButton {
        label,
        destructive: false,
        enabled: true,
    }
}
pub(super) fn paint<'a>(
    area: Rect,
    b: &mut Buffer,
    t: &Theme,
    h: &mut HitMap,
    mut spec: ModalSpec<'a>,
    keys: &[K],
    hints: &[(K, &'a str, &'a str)],
) {
    h.clear();
    spec.hint_entries = hints
        .iter()
        .enumerate()
        .map(|(i, (_, key, label))| HintEntry {
            key,
            label,
            priority: i as u8,
            is_help: false,
        })
        .collect();
    let layout = Frame::paint(area, &spec, t, b);
    for (r, &key) in layout.buttons.into_iter().zip(keys) {
        if !r.is_empty() {
            h.push(r, HitTarget::Key(key, M::NONE));
        }
    }
    for item in layout.hints {
        h.push(
            Rect::new(item.x, area.bottom() - 1, item.width, 1),
            HitTarget::Key(hints[item.original_index].0, M::NONE),
        );
    }
}

fn translated(s: &str) -> &str {
    match s {
        "Left" => "Левая",
        "Right" => "Правая",
        "File" => "Файл",
        "Command" => "Команда",
        "Options" => "Настройки",
        "User Menu" => "Меню пользователя",
        "Slot" => "Слот",
        "History" => "История",
        "Hotlist" => "Избранное",
        "Add" => "Добавить",
        "Full" => "Полный",
        "Brief" => "Краткий",
        "Long" => "Подробный",
        "Name" => "Имя",
        "Ext" => "Расширение",
        "Size" => "Размер",
        "MTime" => "Изменён",
        "Unsorted" => "Без сортировки",
        "Reverse" => "Обратный порядок",
        "View" => "Просмотр",
        "Edit" => "Правка",
        "Copy" => "Копировать",
        "RenMov" => "Переместить",
        "Mkdir" => "Создать папку",
        "Delete" => "Удалить",
        "Chmod" => "Права",
        "Symlink" => "Символическая ссылка",
        "Hardlink" => "Жёсткая ссылка",
        "Refresh" => "Обновить",
        "QuickView" => "Быстрый просмотр",
        "Info" => "Сведения",
        "Compare" => "Сравнить",
        "Find" => "Найти",
        "Panelize" => "Выборка",
        "DiffPair" => "Сравнить файлы",
        "Hidden" => "Скрытые файлы",
        "ExternalMd" => "Внешний редактор Markdown",
        "Agent" => "Агент",
        _ => s,
    }
}
impl FileManagerWidget {
    pub(super) fn draw_overlay(&mut self, area: Rect, b: &mut Buffer, t: &Theme) {
        let lang = self.lang;
        let cancel = lang.tr("Cancel", "Отмена");
        match &self.modal {
            super::Modal::Menu(8, row, _) => {
                use super::super::slot_engine::actions::{ActionContext, draw_action_menu};
                let title = crate::commands::tree::tui::ui::system::wrap::display(
                    lang.tr("Actions · Files", "Действия · Файлы"),
                    t.tier(),
                );
                draw_action_menu(area, b, t, lang, &title, ActionContext::default(), *row);
            }
            super::Modal::Menu(tab, row, paths) => {
                let title = menu::TITLES[*tab];
                let title = if matches!(lang, UiLang::Ru) {
                    translated(title)
                } else {
                    title
                };
                let title = if *tab < 5 {
                    format!(
                        "{} | {title}",
                        lang.tr(
                            "Left File Command Options Right",
                            "Левая Файл Команда Настройки Правая"
                        )
                    )
                } else {
                    title.into()
                };
                let list = matches!(*tab, 6 | 7);
                let mut spec = spec(
                    if list {
                        ModalKind::List
                    } else {
                        ModalKind::Menu
                    },
                    &title,
                );
                let mut labels = menu::labels_for_lang(*tab, paths, lang);
                let mut shortcuts = vec![String::new(); labels.len()];
                for (i, label) in labels.iter_mut().enumerate() {
                    let id = match label.as_str() {
                        "RenMov" => "move",
                        "Hardlink" => "link",
                        "QuickView" => "preview",
                        "Compare" => "quick.compare",
                        "DiffPair" => "diff",
                        "View" | "Edit" | "Copy" | "Mkdir" | "Delete" | "Chmod" | "Symlink"
                        | "History" | "Hotlist" | "Refresh" | "Info" | "Find" | "Panelize"
                        | "Hidden" | "Agent" => &label.to_ascii_lowercase(),
                        _ => "",
                    };
                    let text = if matches!(lang, UiLang::Ru) && (*tab < 6 || (*tab == 7 && i == 0))
                    {
                        translated(label)
                    } else {
                        label.as_str()
                    };
                    if *tab < 6 && !id.is_empty() {
                        shortcuts[i] = self.shortcut(id);
                    }
                    *label = render::safe(text);
                }
                spec.blocks.push(if list {
                    ModalBlock::ListRows(
                        labels
                            .iter()
                            .enumerate()
                            .map(|(i, label)| ListRow {
                                label,
                                active: i == *row,
                            })
                            .collect(),
                    )
                } else {
                    ModalBlock::MenuItems(
                        labels
                            .iter()
                            .enumerate()
                            .map(|(i, label)| MenuItem {
                                label,
                                key: &shortcuts[i],
                                group: None,
                                danger: *tab == 1 && i == 5,
                                active: i == *row,
                            })
                            .collect(),
                    )
                });
                paint(
                    area,
                    b,
                    t,
                    &mut self.hits,
                    spec,
                    &[],
                    &[
                        (K::Enter, "Enter", lang.tr("Choose", "Выбрать")),
                        (K::Esc, "Esc", cancel),
                    ],
                );
            }
            super::Modal::Danger(paths, flight, state) => {
                let (title, items, summary) = history_ux::dialog(paths, flight, lang);
                let mut spec = spec(ModalKind::Danger, title);
                let lines: Vec<_> = items.iter().map(|s| format!("• {s}")).collect();
                spec.blocks
                    .extend(lines.iter().map(|s| ModalBlock::Paragraph(s)));
                spec.blocks.push(if flight.has_exclusions() {
                    ModalBlock::Warning(&summary)
                } else {
                    ModalBlock::Note(&summary)
                });
                let mut delete = button(lang.tr("Delete selected", "Удалить выбранное"));
                delete.destructive = true;
                spec.buttons = vec![button(cancel), delete];
                spec.focused_button = usize::from(state.confirmed_selected);
                paint(
                    area,
                    b,
                    t,
                    &mut self.hits,
                    spec,
                    &[K::Esc, K::Char('y')],
                    &[
                        (K::Enter, "Enter", lang.tr("Choose", "Выбрать")),
                        (K::Esc, "Esc", cancel),
                    ],
                );
            }
            _ => {}
        }
    }
}

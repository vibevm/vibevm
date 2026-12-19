#![deny(unsafe_code)]
use super::widgets::*;
use super::{ContribState, PackageInfo, helpers};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::workspace_tui::tui_store::contrib::EVERYTHING_AREA_ID;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            DangerModalState, DangerOutcome, SegmentedSwitch,
            system::modal::{self, ListRow, ModalBlock::*, ModalButton, ModalKind, ModalSpec},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeSet;

#[derive(Clone)]
pub(super) enum Modal {
    Name {
        rename: bool,
        value: String,
        focus: usize,
    },
    Add {
        switch: SegmentedSwitch,
        value: String,
        focus: usize,
    },
    Scan {
        packages: Vec<PackageInfo>,
        checked: BTreeSet<usize>,
        cursor: usize,
        focus: usize,
        truncated: bool,
    },
    Members {
        area: String,
        checked: BTreeSet<String>,
        cursor: usize,
        focus: usize,
    },
    Danger {
        package: bool,
        id: String,
        state: DangerModalState,
    },
}
impl Modal {
    pub(super) fn add(lang: UiLang) -> Self {
        Self::Add {
            switch: SegmentedSwitch::new(vec![
                lang.tr("Single directory", "Один каталог").into(),
                lang.tr("Scan folder", "Сканировать папку").into(),
            ]),
            value: String::new(),
            focus: 1,
        }
    }
}
fn text_key(value: &mut String, key: KeyEvent) {
    match key.code {
        KeyCode::Backspace => {
            value.pop();
        }
        KeyCode::Char(c)
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                && !c.is_control()
                && value.len() < 4096 =>
        {
            value.push(c)
        }
        _ => {}
    }
}
impl ContribState {
    pub(super) fn modal_key(&mut self, key: KeyEvent, lang: UiLang) {
        let Some(mut modal) = self.modal.take() else {
            return;
        };
        if key.code == KeyCode::Esc {
            self.modal = if matches!(modal, Modal::Scan { .. }) {
                self.add_draft.take().map(|m| *m)
            } else {
                self.member_draft.take().map(|m| *m)
            };
            return;
        }
        let mut close = false;
        let original = modal.clone();
        match &mut modal {
            Modal::Danger { package, id, state } => match state.handle_key(key) {
                DangerOutcome::Cancelled => close = true,
                DangerOutcome::Confirmed => {
                    if *package {
                        self.store.managed_packages.retain(|p| p.id != *id);
                        self.metadata.remove(id);
                    } else if id != EVERYTHING_AREA_ID {
                        self.store.areas.retain(|a| a.id != *id);
                        // The legacy Default area is an ordinary editable custom area.
                        if self.store.default_area_id == *id {
                            self.store.default_area_id = EVERYTHING_AREA_ID.into();
                        }
                    }
                    self.persist();
                    self.area_selection = self
                        .area_selection
                        .min(self.store.areas.len().saturating_sub(1));
                    self.package_selection = 0;
                    close = true;
                }
                _ => {}
            },
            Modal::Name {
                rename,
                value,
                focus,
            } => {
                match key.code {
                    KeyCode::Tab | KeyCode::Down => *focus = (*focus + 1) % 3,
                    KeyCode::BackTab | KeyCode::Up => *focus = (*focus + 2) % 3,
                    KeyCode::Enter if *focus == 0 => *focus = 1,
                    KeyCode::Enter if *focus == 2 => close = true,
                    KeyCode::Enter if *focus == 1 => {
                        let name = value.trim().to_owned();
                        if !name.is_empty() {
                            let accepted = if *rename {
                                let previous = self.store.clone();
                                if let Some(area) = self.store.areas.get_mut(self.area_selection) {
                                    area.name = name.clone();
                                }
                                self.store.sanitize();
                                let accepted = self
                                    .store
                                    .areas
                                    .get(self.area_selection)
                                    .is_some_and(|a| a.name == name);
                                if !accepted {
                                    self.store = previous;
                                }
                                accepted
                            } else {
                                self.new_area(name)
                            };
                            if accepted {
                                self.persist();
                                close = true;
                            } else {
                                self.status =
                                lang.tr("Use a short name with letters, spaces, dots or hyphens","Используйте короткое имя из букв, пробелов, точек или дефисов").into();
                            }
                        }
                    }
                    _ if *focus == 0 => text_key(value, key),
                    _ => {}
                }
            }
            Modal::Add {
                switch,
                value,
                focus,
            } => match key.code {
                KeyCode::Tab | KeyCode::Down => *focus = (*focus + 1) % 4,
                KeyCode::BackTab | KeyCode::Up => *focus = (*focus + 3) % 4,
                KeyCode::Enter if *focus < 2 => *focus += 1,
                KeyCode::Enter if *focus == 3 => close = true,
                KeyCode::Enter if *focus == 2 => {
                    let result = helpers::pasted_path(value);
                    match result {
                        Ok(path) if switch.active() == 0 => match helpers::package_info(&path) {
                            Ok(info) => {
                                if self.add_package(info) {
                                    self.persist();
                                    close = true;
                                } else {
                                    self.status = lang.tr("Package path rejected or managed package limit reached","Путь отклонён или достигнут лимит пакетов").into();
                                }
                            }
                            Err(error) => self.status = localized_error(lang, error),
                        },
                        Ok(path) => match helpers::scan(&path) {
                            Ok(result) => {
                                self.add_draft = Some(Box::new(original));
                                self.modal = Some(Modal::Scan {
                                    checked: (0..result.packages.len()).collect(),
                                    packages: result.packages,
                                    cursor: 0,
                                    focus: 0,
                                    truncated: result.truncated,
                                });
                                return;
                            }
                            Err(error) => self.status = localized_error(lang, error),
                        },
                        Err(error) => self.status = localized_error(lang, error),
                    }
                }
                _ if *focus == 0 => {
                    switch.set_focused(true);
                    switch.handle_key(key);
                }
                _ if *focus == 1 => text_key(value, key),
                _ => {}
            },
            Modal::Scan {
                packages,
                checked,
                cursor,
                focus,
                ..
            } => match key.code {
                KeyCode::Tab => *focus = (*focus + 1) % 3,
                KeyCode::BackTab => *focus = (*focus + 2) % 3,
                KeyCode::Down if *focus == 0 => {
                    *cursor = (*cursor + 1).min(packages.len().saturating_sub(1))
                }
                KeyCode::Up if *focus == 0 => *cursor = cursor.saturating_sub(1),
                KeyCode::Char(' ') | KeyCode::Enter if *focus == 0 => {
                    if !packages.is_empty() && !checked.remove(cursor) {
                        checked.insert(*cursor);
                    }
                }
                KeyCode::Enter if *focus == 1 && !checked.is_empty() => {
                    let mut count = 0;
                    for (i, info) in packages.iter().enumerate() {
                        if checked.contains(&i) && self.add_package(info.clone()) {
                            count += 1;
                        }
                    }
                    self.status = format!(
                        "{}: {count}",
                        lang.tr("Packages added", "Добавлено пакетов")
                    );
                    self.persist();
                    close = true;
                }
                KeyCode::Enter if *focus == 2 => close = true,
                _ => {}
            },
            Modal::Members {
                area,
                checked,
                cursor,
                focus,
            } => match key.code {
                KeyCode::Tab => *focus = (*focus + 1) % 4,
                KeyCode::BackTab => *focus = (*focus + 3) % 4,
                KeyCode::Down if *focus == 0 => {
                    *cursor = (*cursor + 1).min(self.store.managed_packages.len().saturating_sub(1))
                }
                KeyCode::Up if *focus == 0 => *cursor = cursor.saturating_sub(1),
                KeyCode::Char(' ') | KeyCode::Enter if *focus == 0 => {
                    if let Some(p) = self.store.managed_packages.get(*cursor)
                        && !checked.remove(&p.id)
                    {
                        checked.insert(p.id.clone());
                    }
                }
                KeyCode::Enter if *focus == 1 => {
                    self.member_draft = Some(Box::new(modal));
                    self.modal = Some(Modal::add(lang));
                    return;
                }
                KeyCode::Enter if *focus == 2 => {
                    if let Some(a) = self.store.areas.iter_mut().find(|a| a.id == *area) {
                        a.package_ids = checked.iter().cloned().collect();
                    }
                    self.persist();
                    close = true;
                }
                KeyCode::Enter if *focus == 3 => close = true,
                _ => {}
            },
        }
        if close {
            self.add_draft = None;
            self.modal = self.member_draft.take().map(|m| *m);
        } else {
            self.modal = Some(modal);
        }
    }
}

pub(super) fn draw_with_hits(
    modal: &Modal,
    state: &ContribState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    hits.block(area);
    let cancel = lang.tr("Cancel", "Отмена");
    let mut hints = vec![hint("Tab", lang.tr("Next", "Далее")), hint("Esc", cancel)];
    let mut blocks = Vec::new();
    let mut labels = Vec::new();
    let mut actions = Vec::new();
    let mut enabled = true;
    let mut list_cursor = None;
    let value_text;
    let (title, focus) = match modal {
        Modal::Danger { package, id, state } => {
            let id = helpers::safe(id);
            let spec = danger(
                lang,
                state,
                if *package {
                    lang.tr("Remove package", "Убрать пакет")
                } else {
                    lang.tr("Remove area", "Удалить область")
                },
                vec![
                    Heading(lang.tr(
                        "Remove from contributor preferences?",
                        "Удалить из настроек контрибьютора?",
                    )),
                    Paragraph(&id),
                    Note(if *package {
                        lang.tr(
                            "Removes this package from all areas.",
                            "Удаляет пакет из всех областей.",
                        )
                    } else {
                        lang.tr(
                            "Packages remain in Everything.",
                            "Пакеты остаются в области Всё.",
                        )
                    }),
                    Note(lang.tr(
                        "Files on disk are NEVER deleted.",
                        "Файлы на диске НИКОГДА не удаляются.",
                    )),
                ],
            );
            let layout = modal::Modal::paint(area, &spec, theme, buf);
            for i in 0..2 {
                if let Some(rect) = control(&layout, &spec, i, theme) {
                    hits.push(
                        rect,
                        HitTarget::ContribModal {
                            focus: i,
                            index: usize::try_from(state.prompt_id()).ok(),
                            activate: true,
                        },
                    );
                }
            }
            return;
        }
        Modal::Name {
            rename,
            value,
            focus,
        } => {
            value_text = helpers::safe(value);
            enabled = !value.trim().is_empty();
            blocks.push(Fields(vec![field(
                lang.tr("Name", "Название"),
                &value_text,
                *focus == 0,
            )]));
            if !enabled {
                blocks.push(Warning(lang.tr("Enter a name", "Введите название")));
            }
            let action = if *rename {
                lang.tr("Rename area", "Переименовать область")
            } else {
                lang.tr("Create area", "Создать область")
            };
            actions.extend([(2, cancel), (1, action)]);
            (action, *focus)
        }
        Modal::Add {
            switch,
            value,
            focus,
        } => {
            value_text = helpers::safe(value);
            enabled = !value.trim().is_empty();
            blocks.push(Fields(vec![field(
                lang.tr("Path", "Путь"),
                &value_text,
                *focus == 1,
            )]));
            blocks.push(ListRows(vec![
                ListRow {
                    label: lang.tr("Single directory", "Один каталог"),
                    active: *focus == 0 && switch.active() == 0,
                },
                ListRow {
                    label: lang.tr("Scan folder", "Сканировать папку"),
                    active: *focus == 0 && switch.active() == 1,
                },
            ]));
            if !enabled {
                blocks.push(Warning(
                    lang.tr("Enter a directory path", "Введите путь к каталогу"),
                ));
            }
            let action = if switch.active() == 0 {
                lang.tr("Add package", "Добавить пакет")
            } else {
                lang.tr("Scan folder", "Сканировать папку")
            };
            actions.extend([(3, cancel), (2, action)]);
            hints.push(hint("←/→", lang.tr("Mode", "Режим")));
            (action, *focus)
        }
        Modal::Scan {
            packages,
            checked,
            cursor,
            focus,
            truncated,
        } => {
            if *truncated {
                blocks.push(Warning(lang.tr(
                    "Scan limit reached; narrow the folder.",
                    "Достигнут предел сканирования; уточните папку.",
                )));
            }
            enabled = !checked.is_empty();
            if !enabled {
                blocks.push(Warning(
                    lang.tr("Select at least one package", "Выберите хотя бы один пакет"),
                ));
            }
            labels.extend(packages.iter().enumerate().map(|(i, p)| {
                format!(
                    "[{}] {}  {}",
                    if checked.contains(&i) { "✓" } else { " " },
                    helpers::safe(&p.coordinate),
                    helpers::safe(&p.path.to_string_lossy())
                )
            }));
            list_cursor = Some(*cursor);
            actions.extend([(2, cancel), (1, lang.tr("Add packages", "Добавить пакеты"))]);
            (lang.tr("Discovered packages", "Найденные пакеты"), *focus)
        }
        Modal::Members {
            checked,
            cursor,
            focus,
            ..
        } => {
            labels.extend(state.store.managed_packages.iter().map(|p| {
                format!(
                    "[{}] {}",
                    if checked.contains(&p.id) { "✓" } else { " " },
                    helpers::safe(state.coordinate(&p.id).unwrap_or(&p.path))
                )
            }));
            if labels.is_empty() {
                blocks.push(Note(lang.tr("No packages", "Нет пакетов")));
            }
            list_cursor = Some(*cursor);
            actions.extend([
                (3, cancel),
                (1, lang.tr("Add path", "Добавить путь")),
                (2, lang.tr("Save members", "Сохранить состав")),
            ]);
            (lang.tr("Area members", "Состав области"), *focus)
        }
    };
    if let Some(cursor) = list_cursor {
        blocks.push(ListRows(
            labels
                .iter()
                .enumerate()
                .map(|(i, label)| ListRow {
                    label,
                    active: focus == 0 && cursor == i,
                })
                .collect(),
        ));
        hints.push(hint("Space", lang.tr("Select", "Выбор")));
    }
    let focused_button = actions
        .iter()
        .position(|a| a.0 == focus)
        .unwrap_or(usize::MAX);
    if enabled && focused_button < actions.len() {
        hints.insert(0, hint("Enter", actions[focused_button].1));
    }
    let buttons = actions
        .iter()
        .enumerate()
        .map(|(i, (_, label))| ModalButton {
            enabled: enabled || i + 1 < actions.len(),
            ..button(label)
        })
        .collect();
    let spec = ModalSpec {
        kind: if list_cursor.is_some() {
            ModalKind::List
        } else {
            ModalKind::Form
        },
        title,
        blocks,
        buttons,
        focused_button,
        max_width: 96,
        max_height: 26,
        hint_entries: hints,
    };
    let layout = modal::Modal::paint(area, &spec, theme, buf);
    if list_cursor.is_none() && layout.offset == 0 && !layout.body.is_empty() {
        hits.push(
            Rect {
                height: 1,
                ..layout.body
            },
            HitTarget::ContribModal {
                focus: usize::from(matches!(modal, Modal::Add { .. })),
                index: None,
                activate: false,
            },
        );
    }
    for (i, (focus, _)) in actions.into_iter().enumerate() {
        if let Some(rect) = control(&layout, &spec, i, theme) {
            hits.push(
                rect,
                HitTarget::ContribModal {
                    focus,
                    index: None,
                    activate: true,
                },
            );
        }
    }
    for (index, rect) in layout.items {
        hits.push(
            rect,
            if list_cursor.is_some() {
                HitTarget::ContribModal {
                    focus: 0,
                    index: Some(index),
                    activate: true,
                }
            } else {
                HitTarget::ContribSwitch(index)
            },
        );
    }
}
fn localized_error(lang: UiLang, error: String) -> String {
    let ru = match error.as_str() {
        "Directory does not exist" => "Каталог не существует",
        "No vibe.toml in this directory" => "В каталоге нет vibe.toml",
        "Invalid vibe.toml" => "Ошибочный vibe.toml",
        "Cannot read vibe.toml" => "Не удалось прочитать vibe.toml",
        "This is a project, not a publishable package" => "Это проект, а не пакет для публикации",
        "Parent traversal is not supported" => "Переход к родительскому каталогу не поддерживается",
        "Manifest must be a regular file under 1 MiB" => {
            "Манифест должен быть обычным файлом до 1 МиБ"
        }
        _ => "Введите путь к локальному каталогу",
    };
    if lang == UiLang::Ru { ru.into() } else { error }
}

#[cfg(test)]
#[path = "tests_w2c_modals.rs"]
mod tests_w2c_modals;

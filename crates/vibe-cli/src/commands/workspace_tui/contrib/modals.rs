use super::{ContribState, PackageInfo, helpers};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::workspace_tui::tui_store::contrib::EVERYTHING_AREA_ID;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{DangerModal, DangerModalState, DangerOutcome, SegmentedSwitch, Window},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_widgets::paragraph::Paragraph;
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
    pub(super) fn modal_key(&mut self, key: KeyEvent, _lang: UiLang) {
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
            } => match key.code {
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
                                "Use a short name with letters, spaces, dots or hyphens".into();
                        }
                    }
                }
                _ if *focus == 0 => text_key(value, key),
                _ => {}
            },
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
                        Ok(path) if switch.active() == 0 => {
                            match helpers::package_info(&path) {
                                Ok(info) => {
                                    if self.add_package(info) {
                                        self.persist();
                                        close = true;
                                    } else {
                                        self.status = "Package path rejected or managed package limit reached".into();
                                    }
                                }
                                Err(error) => self.status = error,
                            }
                        }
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
                            Err(error) => self.status = error,
                        },
                        Err(error) => self.status = error,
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
                KeyCode::Enter if *focus == 1 => {
                    let mut count = 0;
                    for (i, info) in packages.iter().enumerate() {
                        if checked.contains(&i) && self.add_package(info.clone()) {
                            count += 1;
                        }
                    }
                    self.status = format!("Added {count} packages");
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
                    self.modal = Some(Modal::add(_lang));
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
    if let Modal::Danger { package, id, state } = modal {
        DangerModal::new(
            lang.tr(
                "Remove from contributor preferences?",
                "Удалить из настроек контрибьютора?",
            ),
            vec![
                helpers::safe(id),
                lang.tr(
                    "Files on disk are NEVER deleted.",
                    "Файлы на диске НИКОГДА не удаляются.",
                )
                .into(),
                if *package {
                    lang.tr(
                        "Removes this package from all areas.",
                        "Удаляет пакет из всех областей.",
                    )
                    .into()
                } else {
                    lang.tr(
                        "Packages remain in Everything.",
                        "Пакеты остаются в области Всё.",
                    )
                    .into()
                },
            ],
            lang.tr(
                "Only ~/.vibe/tui/contrib/ is changed",
                "Изменяется только ~/.vibe/tui/contrib/",
            ),
            lang,
        )
        .render(area, buf, theme, state);
        return;
    }
    let compact = |size: u16, cap: u16| size.min(cap).min(size.saturating_sub(2).max(1));
    let (w, h) = match modal {
        Modal::Name { .. } => (compact(area.width, 64), compact(area.height, 9)),
        Modal::Add { .. } => (compact(area.width, 72), compact(area.height, 13)),
        Modal::Scan { .. } | Modal::Members { .. } => (
            area.width.saturating_mul(8) / 10,
            area.height.saturating_mul(3) / 4,
        ),
        Modal::Danger { .. } => return,
    };
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Contributor editor ", " Редактор контрибьютора "),
            theme.title(),
        ),
        w,
        h,
        theme,
    );
    let button = |label: &str, active: bool| {
        Line::styled(
            format!("[ {label} ]"),
            if active {
                theme.selection()
            } else {
                theme.text()
            },
        )
    };
    let mut lines = Vec::new();
    let mut targets: Vec<(usize, HitTarget)> = Vec::new();
    let target = |focus, index, activate| HitTarget::ContribModal {
        focus,
        index,
        activate,
    };
    match modal {
        Modal::Name { value, focus, .. } => {
            targets.extend([
                (0, target(0, None, false)),
                (1, target(1, None, true)),
                (2, target(2, None, true)),
            ]);
            lines.push(Line::styled(
                format!(
                    "{} {}",
                    if *focus == 0 { ">" } else { " " },
                    helpers::safe(value)
                ),
                theme.text(),
            ));
            lines.push(button(lang.tr("OK", "ОК"), *focus == 1));
            lines.push(button(lang.tr("Cancel", "Отмена"), *focus == 2));
        }
        Modal::Add {
            switch,
            value,
            focus,
        } => {
            targets.extend([
                (1, target(1, None, false)),
                (2, target(2, None, true)),
                (3, target(3, None, true)),
            ]);
            let mut switch = switch.clone();
            switch.set_focused(*focus == 0);
            let switch_area = Rect::new(inner.x, inner.y, inner.width, inner.height.min(1));
            for (index, rect) in switch.render_segments(switch_area, buf, theme) {
                hits.push(rect, HitTarget::ContribSwitch(index));
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled(
                format!(
                    "{} Path: {}",
                    if *focus == 1 { ">" } else { " " },
                    helpers::safe(value)
                ),
                theme.text(),
            ));
            lines.push(button(lang.tr("OK", "ОК"), *focus == 2));
            lines.push(button(lang.tr("Cancel", "Отмена"), *focus == 3));
        }
        Modal::Scan {
            packages,
            checked,
            cursor,
            focus,
            truncated,
        } => {
            lines.push(Line::raw(if *truncated {
                lang.tr(
                    "Bounded scan limit reached; narrow the folder to find more.",
                    "Достигнут предел сканирования; выберите папку точнее.",
                )
            } else {
                lang.tr("Select discovered packages", "Выберите найденные пакеты")
            }));
            let height = usize::from(inner.height.saturating_sub(4));
            let start = cursor.saturating_sub(height.saturating_sub(1));
            for (i, p) in packages.iter().enumerate().skip(start).take(height) {
                targets.push((lines.len(), target(0, Some(i), true)));
                lines.push(Line::styled(
                    format!(
                        "[{}] {} {}",
                        if checked.contains(&i) { "✓" } else { " " },
                        helpers::safe(&p.coordinate),
                        helpers::safe(&p.path.to_string_lossy())
                    ),
                    if *focus == 0 && *cursor == i {
                        theme.selection()
                    } else {
                        theme.text()
                    },
                ));
            }
            targets.push((lines.len(), target(1, None, true)));
            lines.push(button(lang.tr("OK", "ОК"), *focus == 1));
            targets.push((lines.len(), target(2, None, true)));
            lines.push(button(lang.tr("Cancel", "Отмена"), *focus == 2));
        }
        Modal::Members {
            checked,
            cursor,
            focus,
            ..
        } => {
            let height = usize::from(inner.height.saturating_sub(4));
            let start = cursor.saturating_sub(height.saturating_sub(1));
            for (i, p) in state
                .store
                .managed_packages
                .iter()
                .enumerate()
                .skip(start)
                .take(height)
            {
                targets.push((lines.len(), target(0, Some(i), true)));
                lines.push(Line::styled(
                    format!(
                        "[{}] {}",
                        if checked.contains(&p.id) { "✓" } else { " " },
                        helpers::safe(state.coordinate(&p.id).unwrap_or(&p.path))
                    ),
                    if *focus == 0 && *cursor == i {
                        theme.selection()
                    } else {
                        theme.text()
                    },
                ));
            }
            targets.push((lines.len(), target(1, None, true)));
            lines.push(button(lang.tr("+ New path", "+ Новый путь"), *focus == 1));
            targets.push((lines.len(), target(2, None, true)));
            lines.push(button(lang.tr("OK", "ОК"), *focus == 2));
            targets.push((lines.len(), target(3, None, true)));
            lines.push(button(lang.tr("Cancel", "Отмена"), *focus == 3));
        }
        Modal::Danger { .. } => {}
    }
    for (row, target) in targets {
        if row < usize::from(inner.height) {
            hits.push(
                Rect::new(
                    inner.x,
                    inner.y + row as u16,
                    lines
                        .get(row)
                        .map_or(0, |line| line.width().min(usize::from(inner.width)) as u16),
                    1,
                ),
                target,
            );
        }
    }
    let skip = usize::from(matches!(modal, Modal::Add { .. }));
    Paragraph::new(lines.into_iter().skip(skip).collect::<Vec<_>>()).render(
        Rect::new(
            inner.x,
            inner.y.saturating_add(skip as u16),
            inner.width,
            inner.height.saturating_sub(skip as u16),
        ),
        buf,
    );
}

#[cfg(test)]
#[path = "tests_w2c_modals.rs"]
mod tests_w2c_modals;

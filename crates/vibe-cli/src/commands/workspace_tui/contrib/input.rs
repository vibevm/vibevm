use super::{ContribState, Outcome, Pane, modals::Modal};
use crate::commands::workspace_tui::tui_store::contrib::EVERYTHING_AREA_ID;
use crate::commands::{tg_i18n::UiLang, tree::tui::ui::DangerModalState};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

pub(super) fn handle(state: &mut ContribState, key: KeyEvent, lang: UiLang) -> Outcome {
    if key.kind == KeyEventKind::Release {
        return Outcome::Keep;
    }
    if state.modal.is_some() {
        state.modal_key(key, lang);
        return Outcome::Keep;
    }
    if state.searching {
        match key.code {
            KeyCode::Esc => {
                state.searching = false;
                state.filter.clear();
            }
            KeyCode::Enter => state.searching = false,
            KeyCode::Backspace => {
                state.filter.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && !c.is_control()
                    && state.filter.len() < 512 =>
            {
                state.filter.push(c)
            }
            _ => {}
        }
        if !state.visible_areas().contains(&state.area_selection)
            && let Some(index) = state.visible_areas().first()
        {
            state.area_selection = *index;
        }
        state.package_selection = 0;
        return Outcome::Keep;
    }
    let Some(key) = state
        .keys
        .event(key, |a| a.group() == super::bindings::GROUP)
    else {
        return Outcome::Keep;
    };
    command(state, key, lang)
}
pub(super) fn command(state: &mut ContribState, key: KeyEvent, lang: UiLang) -> Outcome {
    if key.kind == KeyEventKind::Press
        && key.modifiers.is_empty()
        && state.pane == Pane::Packages
        && matches!(key.code, KeyCode::Char('f' | 'w'))
    {
        if let Some(info) = state
            .selected_package_id()
            .and_then(|id| state.metadata.get(id))
        {
            if key.code == KeyCode::Char('f') {
                return Outcome::OpenFiles(info.path.clone());
            }
            if let Some(c) = state.checkouts.containing(&info.path) {
                return Outcome::FocusWorktree {
                    common_dir: c.common.clone(),
                    path: c.path.clone(),
                };
            }
        }
        state.status = lang
            .tr("Local target unavailable", "Локальная цель недоступна")
            .into();
        return Outcome::Keep;
    }
    match key.code {
        KeyCode::Char('q') => return Outcome::Quit,
        KeyCode::Esc => return Outcome::Keep,
        KeyCode::Char('/') => state.searching = true,
        KeyCode::Tab | KeyCode::BackTab => {
            state.pane = if state.pane == Pane::Areas {
                Pane::Packages
            } else {
                Pane::Areas
            }
        }
        KeyCode::Left => {
            if state.pane == Pane::Packages {
                state.pane = Pane::Areas;
            } else {
                state.folded.insert(state.selected_area_id().into());
            }
        }
        KeyCode::Right => {
            let selected = state.selected_area_id().to_owned();
            state.folded.remove(&selected);
            state.pane = Pane::Packages;
        }
        KeyCode::Up | KeyCode::Char('k') => move_selection(state, -1),
        KeyCode::Down | KeyCode::Char('j') => move_selection(state, 1),
        KeyCode::PageUp => move_selection(state, -10),
        KeyCode::PageDown => move_selection(state, 10),
        KeyCode::Home => move_selection(state, -10000),
        KeyCode::End => move_selection(state, 10000),
        KeyCode::Char('z') => {
            state.accordion = !state.accordion;
            if state.accordion {
                let selected = state.selected_area_id().to_owned();
                state.folded = state
                    .store
                    .areas
                    .iter()
                    .filter(|a| a.id != selected)
                    .map(|a| a.id.clone())
                    .collect();
            } else {
                state.folded.clear();
            }
        }
        KeyCode::Enter if state.pane == Pane::Areas => state.toggle_fold(),
        KeyCode::Char('t') | KeyCode::Enter => {
            if let Some(id) = state.selected_package_id()
                && let Some(p) = state.store.managed_packages.iter().find(|p| p.id == id)
            {
                return Outcome::OpenProject(p.path.clone().into());
            }
        }
        KeyCode::Char(' ') => {
            if state.pane == Pane::Areas {
                state.toggle_fold();
            } else if let Some(id) = state.selected_package_id().map(str::to_owned) {
                let area = state.selected_area_id().to_owned();
                let staged = !state.store.is_staged_in(&area, &id);
                state.store.set_staged_in(&area, &id, staged);
                state.persist();
            }
        }
        KeyCode::Char('a') => state.stage_all(true),
        KeyCode::Char('u') => state.stage_all(false),
        KeyCode::Char('d') => {
            state.store.default_area_id = state.selected_area_id().into();
            state.persist();
        }
        KeyCode::Char('+' | 'A') => state.modal = Some(Modal::add(lang)),
        KeyCode::Char('n') => {
            state.modal = Some(Modal::Name {
                rename: false,
                value: String::new(),
                focus: 0,
            })
        }
        KeyCode::Char('r') if state.selected_area_id() != EVERYTHING_AREA_ID => {
            if let Some(area) = state.store.areas.get(state.area_selection) {
                state.modal = Some(Modal::Name {
                    rename: true,
                    value: area.name.clone(),
                    focus: 0,
                });
            }
        }
        KeyCode::Char('x') if state.selected_area_id() != EVERYTHING_AREA_ID => {
            state.modal = Some(Modal::Danger {
                package: false,
                id: state.selected_area_id().into(),
                state: DangerModalState::default(),
            })
        }
        KeyCode::Char('X') => {
            if let Some(id) = state.selected_package_id().map(str::to_owned) {
                state.modal = Some(Modal::Danger {
                    package: true,
                    id,
                    state: DangerModalState::default(),
                });
            }
        }
        KeyCode::Char('m') if state.selected_area_id() != EVERYTHING_AREA_ID => {
            if let Some(area) = state.store.areas.get(state.area_selection) {
                state.modal = Some(Modal::Members {
                    area: area.id.clone(),
                    checked: area.package_ids.iter().cloned().collect(),
                    cursor: 0,
                    focus: 0,
                });
            }
        }
        KeyCode::Char('e') => {
            return Outcome::EditSettings {
                area_id: state.selected_area_id().into(),
                package_id: if state.pane == Pane::Packages {
                    state.selected_package_id().map(str::to_owned)
                } else {
                    None
                },
            };
        }
        KeyCode::Char('P') => {
            let area_id = state.selected_area_id().to_owned();
            let package_ids = state
                .store
                .areas
                .get(state.area_selection)
                .map(|a| {
                    a.package_ids
                        .iter()
                        .filter(|id| state.store.is_staged_in(&area_id, id))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if package_ids.is_empty() {
                state.status = lang
                    .tr("No staged packages", "Нет выбранных пакетов")
                    .into();
            } else {
                return Outcome::Deploy {
                    area_id,
                    package_ids,
                };
            }
        }
        _ => {}
    }
    Outcome::Keep
}
fn move_selection(state: &mut ContribState, delta: isize) {
    if state.pane == Pane::Areas {
        let areas = state.visible_areas();
        let current = areas
            .iter()
            .position(|i| *i == state.area_selection)
            .unwrap_or(0);
        let next = current
            .saturating_add_signed(delta)
            .min(areas.len().saturating_sub(1));
        if let Some(index) = areas.get(next) {
            state.area_selection = *index;
            state.package_selection = 0;
            if state.accordion {
                let selected = state.selected_area_id().to_owned();
                state.folded = state
                    .store
                    .areas
                    .iter()
                    .filter(|a| a.id != selected)
                    .map(|a| a.id.clone())
                    .collect();
            }
        }
    } else {
        state.package_selection = state
            .package_selection
            .saturating_add_signed(delta)
            .min(state.visible_packages().len().saturating_sub(1));
    }
}

use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::{Pane, ReposState, actions::ActionKind, forms::FormEvent, menu};
use crate::commands::tg_i18n::UiLang;

pub(super) fn handle(state: &mut ReposState, key: KeyEvent, lang: UiLang) -> bool {
    if key.kind == KeyEventKind::Release {
        return false;
    }
    if state.preparation.is_some() {
        if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
            state.preparation = None;
        }
        return false;
    }
    if let Some(form) = state.form.as_mut() {
        match form.handle(key, lang) {
            FormEvent::Keep => {}
            FormEvent::Cancel => state.form = None,
            FormEvent::Submit(action) => {
                state.form = None;
                state.action = Some(action);
            }
        }
        let path = state
            .form
            .as_ref()
            .and_then(|f| f.image_preview_path())
            .map(str::to_owned);
        state.preview.form(&state.root, path.as_deref());
        return false;
    }
    if state.menu_selection.is_some() {
        menu::handle(state, key, lang);
        return false;
    }
    if state.detail {
        match key.code {
            KeyCode::Esc if state.preview.full => state.preview.full = false,
            KeyCode::Esc | KeyCode::Enter => {
                state.detail = false;
                state.preview.clear();
            }
            KeyCode::Char('v') if matches!(state.preview.view, super::preview::View::Image(_)) => {
                state.preview.full = true
            }
            KeyCode::Char('v') if !state.offline => {
                let selected = state.selected_repo().cloned().zip(
                    state
                        .visible_packages()
                        .get(state.package_selection)
                        .map(|p| (*p).clone()),
                );
                if let Some((repo, row)) = selected {
                    state.preview.package(&repo, &row, state.offline, true);
                }
            }
            _ => {}
        }
        return false;
    }
    if state.searching {
        let selected = state.selected_repo().map(|repo| repo.name.clone());
        match key.code {
            KeyCode::Esc | KeyCode::Enter => state.searching = false,
            KeyCode::Backspace => {
                state.filter.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                state.filter.push(c)
            }
            _ => {}
        }
        state.restore_selection(selected.as_deref());
        state.package_selection = 0;
        state.load_selected(false);
        return false;
    }
    if matches!(key.code, KeyCode::F(2) | KeyCode::Char('a')) {
        state.menu_selection = Some(0);
        return false;
    }
    if !key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        && let Some(kind) = ActionKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.shortcut() == key.code)
    {
        menu::start(state, kind, lang);
        return false;
    }
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => return true,
        KeyCode::Char('/') => {
            let selected = state.selected_repo().map(|repo| repo.name.clone());
            state.searching = true;
            state.filter.clear();
            state.restore_selection(selected.as_deref());
        }
        KeyCode::Tab | KeyCode::Left | KeyCode::Right => {
            let selected = state.selected_repo().map(|repo| repo.name.clone());
            state.pane = match key.code {
                KeyCode::Left => Pane::Repos,
                KeyCode::Right => Pane::Packages,
                _ if state.pane == Pane::Repos => Pane::Packages,
                _ => Pane::Repos,
            };
            state.filter.clear();
            state.restore_selection(selected.as_deref());
            state.package_selection = 0;
            state.load_selected(false);
        }
        KeyCode::Up | KeyCode::Char('k') => {
            match state.pane {
                Pane::Repos => state.repo_selection = state.repo_selection.saturating_sub(1),
                Pane::Packages => {
                    state.package_selection = state.package_selection.saturating_sub(1)
                }
            }
            state.load_selected(false);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            match state.pane {
                Pane::Repos => {
                    let n = state.visible_repos().len();
                    state.repo_selection = (state.repo_selection + 1).min(n.saturating_sub(1));
                    state.package_selection = 0;
                }
                Pane::Packages => {
                    let n = state.visible_packages().len();
                    state.package_selection =
                        (state.package_selection + 1).min(n.saturating_sub(1));
                }
            }
            state.load_selected(false);
        }
        KeyCode::Enter
            if state.pane == Pane::Packages
                && state
                    .visible_packages()
                    .get(state.package_selection)
                    .is_some() =>
        {
            state.detail = true;
            let selected = state.selected_repo().cloned().zip(
                state
                    .visible_packages()
                    .get(state.package_selection)
                    .map(|p| (*p).clone()),
            );
            if let Some((repo, row)) = selected {
                state.preview.package(&repo, &row, state.offline, false);
            }
        }
        KeyCode::Char('r') => {
            state.reload_repos();
            state.load_selected(true);
        }
        _ => {}
    }
    false
}

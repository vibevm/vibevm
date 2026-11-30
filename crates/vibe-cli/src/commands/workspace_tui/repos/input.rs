use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::{Pane, ReposState};
use crate::commands::tg_i18n::UiLang;

pub(super) fn handle(state: &mut ReposState, key: KeyEvent, _lang: UiLang) -> bool {
    if key.kind == KeyEventKind::Release {
        return false;
    }
    if state.detail {
        if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
            state.detail = false;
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
            state.detail = true
        }
        KeyCode::Char('r') => {
            state.reload_repos();
            state.load_selected(true);
        }
        _ => {}
    }
    false
}

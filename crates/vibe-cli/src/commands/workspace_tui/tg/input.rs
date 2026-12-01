use super::{Outcome, Row, TgState, actions};
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

pub(super) fn handle(state: &mut TgState, key: KeyEvent, lang: UiLang) -> Outcome {
    if key.kind == KeyEventKind::Release {
        return Outcome::None;
    }
    if let Some(share) = &mut state.share {
        if share.handle(key, lang) {
            state.share = None;
        }
        return Outcome::None;
    }
    // Repository sharing shadows account status only on a nested repository.
    if !state.overlay.active() && key.code == KeyCode::Char('s') {
        let public_repo = state.rows().get(state.selected).and_then(|row| match row {
            Row::Repo(a, i) => state.repo(*a, *i),
            _ => None,
        });
        if let Some(repo) = public_repo {
            state.share = Some(super::super::share_modal::ShareModal::repository(
                &repo.name,
                repo.public_source.as_deref(),
            ));
            return Outcome::None;
        }
    }
    let target = state.target();
    match state.overlay.handle(key, &target, lang) {
        actions::Reply::Handled => return Outcome::None,
        actions::Reply::Submit(action) => return Outcome::Action(action),
        actions::Reply::Pass => {}
    }
    let rows = state.rows();
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => return Outcome::Quit,
        KeyCode::Up | KeyCode::Char('k') => state.selected = state.selected.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => {
            state.selected = (state.selected + 1).min(rows.len().saturating_sub(1))
        }
        KeyCode::Char('r') => state.reload(),
        KeyCode::Enter => {
            if let Some(Row::Repo(a, i)) = rows.get(state.selected)
                && let Some(repo) = state.repo(*a, *i)
            {
                return Outcome::Jump(repo.name.clone());
            }
        }
        KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') => match rows.get(state.selected) {
            Some(Row::Account(i)) => {
                let alias = state.snapshot.accounts[*i].alias.clone();
                let closed = state.collapsed.contains(&alias);
                if key.code == KeyCode::Right || (key.code == KeyCode::Char(' ') && closed) {
                    state.collapsed.remove(&alias);
                } else if key.code == KeyCode::Left || key.code == KeyCode::Char(' ') {
                    state.collapsed.insert(alias);
                }
            }
            Some(Row::Unbound) => match key.code {
                KeyCode::Right => state.unbound_collapsed = false,
                KeyCode::Left => state.unbound_collapsed = true,
                _ => state.unbound_collapsed = !state.unbound_collapsed,
            },
            _ => {}
        },
        _ => {}
    }
    Outcome::None
}

#![deny(unsafe_code)]
use super::{Outcome, Row, TgState, actions, routing::NetworkFocus};
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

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
    if state.help_open {
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
            state.help_open = false;
        }
        return Outcome::None;
    }
    // Capture every key before shell navigation or action dispatch while editing.
    if state.filter_active {
        let selected = state.row_key();
        match key.code {
            KeyCode::Esc => state.reset_filter(),
            KeyCode::Enter => state.filter_active = false,
            KeyCode::Backspace => {
                state.filter.pop();
                state.restore_selection(selected);
            }
            KeyCode::Char(c)
                if !c.is_control()
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if state.filter.chars().count() < 128 {
                    state.filter.push(c);
                }
                state.restore_selection(selected);
            }
            _ => {}
        }
        return Outcome::None;
    }
    if (state.hosts.captures()
        || matches!(
            state.selected_node(),
            Some(Row::Provider(super::TransportKind::Hosts))
        ))
        && state.hosts.handle(key.code)
    {
        return Outcome::None;
    }
    let Some(key) = state.translate(key) else {
        return Outcome::None;
    };
    if (state.torrent_modal.active()
        || matches!(
            state.selected_node(),
            Some(Row::Provider(super::TransportKind::Torrent) | Row::TorrentItem(_))
        ))
        && let Some(outcome) = super::torrent_actions::handle(state, key, lang)
    {
        return outcome;
    }
    let target = state.target();
    if state.overlay.active() || action_key(state.selected_node(), key.code) {
        match state.overlay.handle(key, &target, lang) {
            actions::Reply::Handled => return Outcome::None,
            actions::Reply::Submit(action) => return submit(state, action),
            actions::Reply::Pass => {}
        }
    }
    match key.code {
        KeyCode::Char('q') => return Outcome::Quit,
        KeyCode::Esc if !state.filter.is_empty() => state.reset_filter(),
        KeyCode::Esc => return Outcome::None,
        KeyCode::Char('/') => state.filter_active = true,
        KeyCode::Char('?') => state.help_open = true,
        KeyCode::Tab | KeyCode::BackTab => {
            state.focus = match state.focus {
                NetworkFocus::Tree => NetworkFocus::Details,
                NetworkFocus::Details => NetworkFocus::Tree,
            }
        }
        KeyCode::Up | KeyCode::Char('k') => state.selected = state.selected.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => {
            state.selected = (state.selected + 1).min(state.rows().len().saturating_sub(1))
        }
        KeyCode::Home => state.selected = 0,
        KeyCode::End => state.selected = state.rows().len().saturating_sub(1),
        KeyCode::Char('r' | 'R') => state.reload(),
        KeyCode::Enter => {
            if let Some(Row::SpotRepo(a, i)) = state.selected_node()
                && let Some(repo) = state.repo(a, i)
            {
                return Outcome::Jump(repo.name.clone());
            }
        }
        KeyCode::Left => state.fold(Some(false)),
        KeyCode::Right => state.fold(Some(true)),
        KeyCode::Char(' ') => state.fold(None),
        _ => {}
    }
    Outcome::None
}

fn action_key(node: Option<Row>, key: KeyCode) -> bool {
    if matches!(
        node,
        Some(
            Row::Provider(super::TransportKind::Torrent | super::TransportKind::Hosts)
                | Row::TorrentItem(_)
        )
    ) {
        return false;
    }
    if key == KeyCode::F(8) {
        return matches!(node, Some(Row::Provider(super::TransportKind::Telegram)));
    }
    if matches!(key, KeyCode::Char('a') | KeyCode::F(2)) {
        return true;
    }
    match node {
        Some(Row::Provider(_)) | None => matches!(
            key,
            KeyCode::Char('l' | 'S' | 'D' | 'K' | 'X' | 'm' | 'P' | 'u')
        ),
        Some(Row::TelegramAccount(_)) => {
            matches!(key, KeyCode::Char('d' | 's' | 'n' | 'c' | 'x' | 'X'))
        }
        Some(Row::SpotRepo(..)) => matches!(key, KeyCode::Char('s' | 'b' | 't' | 'i')),
        Some(Row::TorrentItem(_)) => false,
        Some(Row::TelegramUnbound) => key == KeyCode::Char('f'),
    }
}

fn submit(state: &mut TgState, action: actions::PendingAction) -> Outcome {
    match action {
        actions::PendingAction::CreateSpot { account } => Outcome::CreateSpot(account),
        actions::PendingAction::Toggle { repo, enabled } => Outcome::RepoToggle(repo, enabled),
        actions::PendingAction::Info { repo } => Outcome::RepoInfo(repo),
        actions::PendingAction::Share { repo } => {
            let source = state
                .snapshot
                .accounts
                .iter()
                .flat_map(|account| &account.repos)
                .chain(&state.snapshot.unbound)
                .find(|candidate| candidate.name == repo)
                .and_then(|candidate| candidate.public_source.as_deref());
            state.share = Some(super::super::share_modal::ShareModal::repository(
                &repo, source,
            ));
            Outcome::None
        }
        other => Outcome::Action(other),
    }
}

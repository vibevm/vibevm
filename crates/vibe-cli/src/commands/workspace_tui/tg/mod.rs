#![deny(unsafe_code)]
//! Telegram account and repository browser. Loading never runs on the render path.
pub(super) mod actions;
mod bindings;
mod danger;
mod data;
pub(super) mod executor;
mod health;
mod hosts;
mod input;
mod mouse;
pub(super) mod torrent_actions;
mod torrent_data;
#[cfg(test)]
mod torrent_tests;
#[cfg(test)]
use crate::commands::tree::tui::theme::Theme;
#[cfg(test)]
use ratatui_core::{buffer::Buffer, layout::Rect};

mod preferences;
mod render;
mod routing;
#[cfg(test)]
mod routing_tests;
mod search;

use crate::commands::tg_i18n::UiLang;
use health::{AccountHealth, RecentActivity};
use ratatui_crossterm::crossterm::event::KeyEvent;
use routing::{NetworkFocus, NetworkNode, TransportKind};
use std::collections::{HashMap, HashSet};
type Row = NetworkNode;
use std::sync::mpsc::{self, Receiver, Sender};

pub(super) enum Outcome {
    None,
    Quit,
    Jump(String),
    CreateSpot(String),
    RepoToggle(String, bool),
    RepoInfo(String),
    Action(actions::PendingAction),
}

pub(super) struct TgState {
    keys: super::log::live_keys::LiveKeys,
    snapshot: data::Snapshot,
    selected: usize,
    provider_collapsed: bool,
    hosts: hosts::View,
    torrent_collapsed: bool,
    torrent_modal: torrent_actions::Modal,
    focus: NetworkFocus,
    remote_ssh: bool,
    filter: String,
    filter_active: bool,
    help_open: bool,
    health: HashMap<String, AccountHealth>,
    restored_health: HashMap<String, AccountHealth>,
    restored_collapsed: HashSet<String>,
    activity: HashMap<Option<String>, RecentActivity>,
    collapsed: HashSet<String>,
    unbound_collapsed: bool,
    refreshed: Option<std::time::Instant>,
    loading: bool,
    pending: bool,
    error: bool,
    overlay: actions::Overlay,
    share: Option<super::share_modal::ShareModal>,
    tx: Sender<anyhow::Result<data::Snapshot>>,
    rx: Receiver<anyhow::Result<data::Snapshot>>,
}
impl Default for TgState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            keys: Default::default(),
            snapshot: data::Snapshot::default(),
            selected: 0,
            provider_collapsed: false,
            hosts: Default::default(),
            torrent_collapsed: false,
            torrent_modal: torrent_actions::Modal::default(),
            focus: NetworkFocus::Tree,
            remote_ssh: crate::commands::tg_daemon::is_remote_ssh(),
            filter: String::new(),
            filter_active: false,
            help_open: false,
            health: HashMap::new(),
            restored_health: HashMap::new(),
            restored_collapsed: HashSet::new(),
            activity: HashMap::new(),
            collapsed: HashSet::new(),
            unbound_collapsed: false,
            refreshed: None,
            loading: false,
            pending: false,
            error: false,
            overlay: actions::Overlay::default(),
            share: None,
            tx,
            rx,
        }
    }
}
impl TgState {
    pub(super) fn telegram_selected(&self) -> bool {
        !matches!(
            self.selected_node(),
            Some(
                Row::Provider(TransportKind::Hosts | TransportKind::Torrent) | Row::TorrentItem(_)
            )
        )
    }
    pub(super) fn daemon_running(&self) -> bool {
        self.snapshot.daemon.running
    }
    pub(super) fn activate(&mut self) {
        self.reload();
    }
    pub(super) fn reload(&mut self) {
        self.hosts.refresh();
        self.refreshed = Some(std::time::Instant::now());
        if self.loading {
            self.pending = true;
            return;
        }
        self.loading = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(data::load());
        });
    }
    pub(super) fn poll(&mut self) -> bool {
        if !self.loading
            && self
                .refreshed
                .is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(30))
        {
            self.reload();
        }
        let mut changed = self.hosts.poll();
        while let Ok(result) = self.rx.try_recv() {
            changed = true;
            self.loading = false;
            if self.pending {
                self.pending = false;
                self.reload();
                continue;
            }
            let selected = self.row_key();
            match result {
                Ok(snapshot) => {
                    self.snapshot = snapshot;
                    self.apply_restored_ui();
                    self.error = false;
                }
                Err(_) => self.error = true,
            }
            let rows = self.rows();
            self.selected = selected
                .and_then(|key| rows.iter().position(|row| self.key(row) == key))
                .unwrap_or_else(|| self.selected.min(rows.len().saturating_sub(1)));
        }
        changed
    }
    fn repo(&self, account: Option<usize>, index: usize) -> Option<&data::Repo> {
        match account {
            Some(i) => self.snapshot.accounts.get(i)?.repos.get(index),
            None => self.snapshot.unbound.get(index),
        }
    }
    fn key(&self, row: &Row) -> (u8, String) {
        match row {
            Row::Provider(TransportKind::Hosts) => (3, "hosts".into()),
            Row::Provider(TransportKind::Telegram) => (3, "telegram".into()),
            Row::Provider(TransportKind::Torrent) => (3, "torrent".into()),
            Row::TorrentItem(i) => (4, self.snapshot.torrent.entries[*i].info_hash.clone()),
            Row::TelegramAccount(i) => (0, self.snapshot.accounts[*i].alias.clone()),
            Row::TelegramUnbound => (1, String::new()),
            Row::SpotRepo(a, i) => (
                2,
                self.repo(*a, *i)
                    .map(|r| r.name.clone())
                    .unwrap_or_default(),
            ),
        }
    }
    fn row_key(&self) -> Option<(u8, String)> {
        self.rows().get(self.selected).map(|r| self.key(r))
    }
    fn target(&self) -> actions::Target {
        let mut target = actions::Target {
            accounts: self
                .snapshot
                .accounts
                .iter()
                .map(|a| a.alias.clone())
                .collect(),
            account_ids: self
                .snapshot
                .accounts
                .iter()
                .filter(|a| !a.account_id.is_empty())
                .map(|a| (a.alias.clone(), a.account_id.clone()))
                .collect(),
            context: match self.selected_node() {
                Some(Row::TelegramAccount(_)) => actions::Context::Account,
                Some(Row::SpotRepo(..)) => actions::Context::Repo,
                Some(Row::TelegramUnbound) => actions::Context::Unbound,
                _ => actions::Context::Provider,
            },
            unbound_repos: self
                .snapshot
                .unbound
                .iter()
                .map(|repo| repo.name.clone())
                .collect(),
            ..Default::default()
        };
        match self.rows().get(self.selected) {
            Some(Row::TelegramAccount(i)) => {
                target.account = Some(self.snapshot.accounts[*i].alias.clone())
            }
            Some(Row::SpotRepo(a, i)) => {
                if let Some(repo) = self.repo(*a, *i) {
                    target.repo = Some(repo.name.clone());
                    target.repo_enabled = repo.enabled;
                    target.account = a.map(|index| self.snapshot.accounts[index].alias.clone());
                }
            }
            _ => {}
        }
        target.is_default = target.account.as_ref().is_some_and(|alias| {
            self.snapshot
                .accounts
                .iter()
                .any(|a| a.alias == *alias && a.is_default)
        });
        target
    }
    pub(super) fn captures_keys(&self) -> bool {
        self.hosts.captures()
            || self.share.is_some()
            || self.torrent_modal.active()
            || self.overlay.active()
            || self.filter_active
            || self.help_open
    }
    #[cfg(test)]
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        render::draw(self, area, buf, theme, lang);
        routing::draw_inline(self, area, buf, theme, lang);
        self.overlay.draw(area, buf, theme, lang);
        self.torrent_modal
            .draw(area, buf, theme, lang, &mut Default::default());
        if let Some(share) = &self.share {
            share.draw(area, buf, theme, lang);
        }
    }
    pub(super) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> Outcome {
        input::handle(self, key, lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

    #[test]
    fn screen_navigation_and_redaction_share_real_shell() {
        use crate::commands::workspace_tui::{Screen, WorkspaceApp, shell, snapshot_headless};
        use ratatui_crossterm::crossterm::event::Event;
        let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        for (lang, cols, rows, title) in [
            (UiLang::En, 100, 30, "Routing & Transports"),
            (UiLang::Ru, 72, 24, "Маршруты и транспорт"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut app = WorkspaceApp::new(Screen::Tree, None, root.path().into(), None, true);
            app.lang = lang;
            app.active = Screen::Network;
            app.tg.snapshot.accounts.push(data::Account {
                alias: "+12025550123".into(),
                is_default: true,
                session_present: true,
                storage: "keyring".into(),
                repos: vec![data::Repo {
                    name: "demo".into(),
                    channel_label: "https://t.me/+INVITE_SENTINEL".into(),
                    enabled: true,
                    mode: "raw".into(),
                    ..Default::default()
                }],
                ..Default::default()
            });
            let image = snapshot_headless(
                &mut app,
                cols,
                rows,
                &[key(KeyCode::Down), key(KeyCode::Down)],
            )
            .unwrap();
            assert!(image.contains(title));
            assert!(image.contains("demo"));
            assert!(!image.contains("12025550123") && !image.contains("INVITE_SENTINEL"));
            assert!(matches!(
                shell::handle(&key(KeyCode::Enter), &mut app).unwrap(),
                rat_salsa::Control::Changed
            ));
            assert_eq!(app.active, Screen::Repos);
        }
    }
    #[test]
    fn nested_share_captures_keys_but_account_s_remains_status() {
        let mut state = TgState::default();
        state.snapshot.accounts.push(data::Account {
            alias: "work".into(),
            repos: vec![data::Repo {
                name: "demo".into(),
                public_source: Some("https://t.me/publicrepo".into()),
                channel_label: "https://t.me/+INVITE_SENTINEL".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        state.handle(key(KeyCode::Down), UiLang::En);
        state.handle(key(KeyCode::Down), UiLang::En);
        state.handle(key(KeyCode::Char('s')), UiLang::En);
        assert!(state.share.is_some());
        assert!(state.captures_keys());
        assert!(!state.overlay.active());
        let area = Rect::new(0, 0, 110, 30);
        let mut buf = Buffer::empty(area);
        state.draw(area, &mut buf, &Theme::default(), UiLang::En);
        let image: String = buf.content.iter().map(|cell| cell.symbol()).collect();
        assert!(image.contains("spot-telegram-publicrepo"));
        assert!(!image.contains("INVITE_SENTINEL"));
        state.handle(key(KeyCode::Esc), UiLang::En);
        assert!(!state.captures_keys());
        state.handle(key(KeyCode::Up), UiLang::En);
        state.handle(key(KeyCode::Char('s')), UiLang::En);
        assert!(state.share.is_none());
        assert!(state.overlay.active());
        assert!(
            matches!(state.handle(key(KeyCode::Enter), UiLang::En), Outcome::Action(actions::PendingAction::Status { account }) if account == "work")
        );
    }

    #[test]
    fn unbound_tree_folds_and_jump_preserves_real_name() {
        let mut state = TgState::default();
        state.snapshot.unbound.push(data::Repo {
            name: "repo-name".into(),
            mode: "raw".into(),
            channel_label: String::new(),
            public_source: None,
            enabled: true,
            depth: 0,
            account_alias: None,
            ..Default::default()
        });
        assert_eq!(state.rows().len(), 5);
        state.selected = 1;
        let lang = UiLang::En;
        state.handle(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE), lang);
        assert_eq!(state.rows().len(), 4);
        state.handle(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), lang);
        state.handle(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), lang);
        assert!(
            matches!(state.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), lang), Outcome::Jump(name) if name == "repo-name")
        );
    }
}

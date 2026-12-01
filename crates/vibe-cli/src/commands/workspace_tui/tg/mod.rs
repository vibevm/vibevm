//! Telegram account and repository browser. Loading never runs on the render path.
pub(super) mod actions;
mod danger;
mod data;
pub(super) mod executor;
mod input;
mod render;
mod search;

use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::KeyEvent;
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};

pub(super) enum Outcome {
    None,
    Quit,
    Jump(String),
    Action(actions::PendingAction),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Account(usize),
    Unbound,
    Repo(Option<usize>, usize),
}

pub(super) struct TgState {
    snapshot: data::Snapshot,
    selected: usize,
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
            snapshot: data::Snapshot::default(),
            selected: 0,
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
    pub(super) fn activate(&mut self) {
        self.reload();
    }
    pub(super) fn reload(&mut self) {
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
        let mut changed = false;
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
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (i, account) in self.snapshot.accounts.iter().enumerate() {
            rows.push(Row::Account(i));
            if !self.collapsed.contains(&account.alias) {
                rows.extend((0..account.repos.len()).map(|j| Row::Repo(Some(i), j)));
            }
        }
        if !self.snapshot.unbound.is_empty() {
            rows.push(Row::Unbound);
            if !self.unbound_collapsed {
                rows.extend((0..self.snapshot.unbound.len()).map(|j| Row::Repo(None, j)));
            }
        }
        rows
    }
    fn repo(&self, account: Option<usize>, index: usize) -> Option<&data::Repo> {
        match account {
            Some(i) => self.snapshot.accounts.get(i)?.repos.get(index),
            None => self.snapshot.unbound.get(index),
        }
    }
    fn key(&self, row: &Row) -> (u8, String) {
        match row {
            Row::Account(i) => (0, self.snapshot.accounts[*i].alias.clone()),
            Row::Unbound => (1, String::new()),
            Row::Repo(a, i) => (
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
            ..Default::default()
        };
        match self.rows().get(self.selected) {
            Some(Row::Account(i)) => {
                target.account = Some(self.snapshot.accounts[*i].alias.clone())
            }
            Some(Row::Repo(a, i)) => {
                if let Some(repo) = self.repo(*a, *i) {
                    target.repo = Some(repo.name.clone());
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
        self.share.is_some() || self.overlay.active()
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        render::draw(self, area, buf, theme, lang);
        self.overlay.draw(area, buf, theme, lang);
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
            (UiLang::En, 100, 30, "Telegram accounts"),
            (UiLang::Ru, 72, 24, "Учётные записи Telegram"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut app = WorkspaceApp::new(Screen::Tree, None, root.path().into(), None, true);
            app.lang = lang;
            app.active = Screen::Telegram;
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
            let image = snapshot_headless(&mut app, cols, rows, &[key(KeyCode::Down)]).unwrap();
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
        });
        assert_eq!(state.rows().len(), 2);
        let lang = UiLang::En;
        state.handle(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE), lang);
        assert_eq!(state.rows().len(), 1);
        state.handle(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), lang);
        state.handle(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), lang);
        assert!(
            matches!(state.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), lang), Outcome::Jump(name) if name == "repo-name")
        );
    }
}

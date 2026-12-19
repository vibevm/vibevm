#![deny(unsafe_code)]
//! Restore form: Enter never advances or submits an input field.
use super::{CacheOutcome, CacheSnapshot};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RestoreMode {
    Raw,
    Plain,
    Encrypted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatKind {
    PrivateChannel,
    PublicChannel,
    Supergroup,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RestoreRequest {
    pub source_cache_id: String,
    pub fingerprint: String,
    pub target_account: String,
    pub new_alias: String,
    pub new_title: String,
    pub mode: RestoreMode,
    pub chat_kind: ChatKind,
    pub handle: Option<String>,
    pub export_access_path: Option<String>,
    pub allow_partial: bool,
}
pub(super) struct Wizard {
    pub repo: usize,
    pub focus: usize,
    pub account: usize,
    pub alias: String,
    pub title: String,
    pub mode: RestoreMode,
    pub kind: ChatKind,
    pub handle: String,
    pub export: String,
    pub partial: bool,
    pub invalid: bool,
}
impl Wizard {
    pub fn new(repo: usize) -> Self {
        Self {
            repo,
            focus: 0,
            account: 0,
            alias: String::new(),
            title: String::new(),
            mode: RestoreMode::Encrypted,
            kind: ChatKind::PrivateChannel,
            handle: String::new(),
            export: String::new(),
            partial: false,
            invalid: false,
        }
    }
    pub fn handle(&mut self, key: KeyEvent, snapshot: &CacheSnapshot) -> CacheOutcome {
        match key.code {
            KeyCode::Esc => return CacheOutcome::Close,
            KeyCode::Tab | KeyCode::Down => self.focus = (self.focus + 1) % 11,
            KeyCode::BackTab | KeyCode::Up => self.focus = (self.focus + 10) % 11,
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                if matches!(self.focus, 0 | 3 | 4 | 7) =>
            {
                let reverse = key.code == KeyCode::Left;
                match self.focus {
                    0 if !snapshot.accounts.is_empty() => {
                        let n = snapshot.accounts.len();
                        self.account = (self.account + if reverse { n - 1 } else { 1 }) % n;
                    }
                    3 => {
                        self.mode = match (self.mode, reverse) {
                            (RestoreMode::Encrypted, false) | (RestoreMode::Plain, true) => {
                                RestoreMode::Raw
                            }
                            (RestoreMode::Raw, false) | (RestoreMode::Encrypted, true) => {
                                RestoreMode::Plain
                            }
                            _ => RestoreMode::Encrypted,
                        }
                    }
                    4 => {
                        self.kind =
                            match (self.kind, reverse) {
                                (ChatKind::PrivateChannel, false)
                                | (ChatKind::Supergroup, true) => ChatKind::PublicChannel,
                                (ChatKind::PublicChannel, false)
                                | (ChatKind::PrivateChannel, true) => ChatKind::Supergroup,
                                _ => ChatKind::PrivateChannel,
                            }
                    }
                    7 => self.partial = !self.partial,
                    _ => {}
                }
            }
            KeyCode::Enter if self.focus == 10 => return CacheOutcome::Close,
            KeyCode::Enter if self.focus == 9 => {
                if let Some(request) = self.request(snapshot) {
                    return CacheOutcome::Restore(request);
                }
                self.invalid = true;
            }
            KeyCode::Char(c) if !c.is_control() => {
                if let Some(text) = self.text_mut()
                    && text.chars().count() < 256
                {
                    text.push(c);
                }
            }
            KeyCode::Backspace => {
                if let Some(text) = self.text_mut() {
                    text.pop();
                }
            }
            _ => {}
        }
        CacheOutcome::None
    }
    fn text_mut(&mut self) -> Option<&mut String> {
        match self.focus {
            1 => Some(&mut self.alias),
            2 => Some(&mut self.title),
            5 => Some(&mut self.handle),
            6 => Some(&mut self.export),
            _ => None,
        }
    }
    pub(super) fn request(&self, snapshot: &CacheSnapshot) -> Option<RestoreRequest> {
        let source = snapshot.repos.get(self.repo)?;
        let account = snapshot.accounts.get(self.account)?;
        let alias = self.alias.trim();
        let title = self.title.trim();
        let handle = self.handle.trim().trim_start_matches('@');
        if snapshot.fingerprint.is_empty()
            || alias.is_empty()
            || alias.len() > 64
            || !alias
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            || snapshot
                .existing_aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case(alias))
            || title.is_empty()
            || title.chars().any(char::is_control)
            || (!self.partial && source.packages.iter().any(|p| !p.archive_present))
            || (!handle.is_empty()
                && (!(5..=32).contains(&handle.len())
                    || !handle
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphabetic)
                    || !handle
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_')))
            || (self.kind == ChatKind::PublicChannel && handle.is_empty())
            || (self.mode != RestoreMode::Encrypted && !self.export.trim().is_empty())
            || self.export.chars().any(char::is_control)
        {
            return None;
        }
        Some(RestoreRequest {
            source_cache_id: source.id.clone(),
            fingerprint: snapshot.fingerprint.clone(),
            target_account: account.clone(),
            new_alias: alias.into(),
            new_title: title.into(),
            mode: self.mode,
            chat_kind: self.kind,
            handle: (!handle.is_empty()).then(|| handle.into()),
            export_access_path: (!self.export.trim().is_empty()).then(|| self.export.trim().into()),
            allow_partial: self.partial,
        })
    }
}

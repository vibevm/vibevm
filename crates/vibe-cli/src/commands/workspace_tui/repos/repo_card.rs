//! A repository profile pins its destination and stages only explicitly changed fields.
use super::{
    actions::{ActionKind, ActionTarget, PendingAction},
    data::RepoEntry,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Fields {
    pub title: String,
    pub about: String,
    pub account: String,
    pub depth: String,
    pub enabled: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    View,
    Edit,
    Confirm,
    Discard,
    Saving,
}
pub(super) struct RepoCard {
    pub repo: RepoEntry,
    pub target: ActionTarget,
    pub original: Fields,
    pub fields: Fields,
    pub accounts: Vec<String>,
    pub generation: Option<u64>,
    pub packages: Option<usize>,
    pub cache_bytes: Option<u64>,
    pub mode: Mode,
    pub focus: usize,
    pub error: bool,
    pub failed: bool,
    pub accept_cached_metadata: bool,
}
pub(super) enum Event {
    Keep,
    Close,
    Share,
    Action(ActionKind),
    Save(Vec<PendingAction>),
}
impl RepoCard {
    pub(super) fn new(repo: RepoEntry, mut target: ActionTarget, packages: Option<usize>) -> Self {
        target.coordinate = None;
        let fields = Fields {
            // Unknown metadata is never submitted unless the user actually changes it.
            title: String::new(),
            about: String::new(),
            account: repo
                .registry
                .as_ref()
                .and_then(|r| r.spot.as_ref())
                .and_then(|s| s.account.clone())
                .unwrap_or_else(|| "default".into()),
            depth: repo.depth.unwrap_or(20).to_string(),
            enabled: repo.enabled,
        };
        let mut accounts = vec!["default".into()];
        if !accounts.contains(&fields.account) {
            accounts.push(fields.account.clone());
        }
        Self {
            repo,
            target,
            original: fields.clone(),
            fields,
            accounts,
            generation: None,
            packages,
            cache_bytes: None,
            mode: Mode::View,
            focus: 0,
            error: false,
            failed: false,
            accept_cached_metadata: true,
        }
    }
    pub(super) fn dirty(&self) -> bool {
        self.original != self.fields
    }
    pub(super) fn dismissible(&self) -> bool {
        self.mode == Mode::View && !self.dirty()
    }
    pub(super) fn writable(&self) -> bool {
        ActionKind::EditSettings.available(&self.target)
    }
    pub(super) fn batch(&self) -> Option<Vec<PendingAction>> {
        let mut values = BTreeMap::new();
        for (key, old, new) in [
            ("title", &self.original.title, &self.fields.title),
            ("about", &self.original.about, &self.fields.about),
            ("depth", &self.original.depth, &self.fields.depth),
            ("account", &self.original.account, &self.fields.account),
        ] {
            if old != new {
                values.insert(key.into(), new.clone());
            }
        }
        if values.get("title").is_some_and(|s| s.trim().is_empty())
            || self.fields.depth.parse::<u32>().is_err()
            || !self.accounts.contains(&self.fields.account)
        {
            return None;
        }
        let mut batch = Vec::new();
        if !values.is_empty() {
            batch.push(ActionKind::EditSettings.pending(self.target.clone(), values));
        }
        if self.fields.enabled != self.original.enabled {
            batch.push(ActionKind::Toggle.pending(self.target.clone(), BTreeMap::new()));
        }
        Some(batch)
    }
    pub(super) fn handle(&mut self, key: KeyEvent) -> Event {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let close = key.code == KeyCode::Esc || (ctrl && key.code == KeyCode::Char('w'));
        if self.mode == Mode::Saving {
            return Event::Keep;
        }
        if matches!(self.mode, Mode::Confirm | Mode::Discard) {
            if key.code == KeyCode::Char('y') {
                if self.mode == Mode::Discard {
                    return Event::Close;
                }
                if let Some(batch) = self.batch()
                    && !batch.is_empty()
                {
                    self.mode = Mode::Saving;
                    return Event::Save(batch);
                }
            } else if close || key.code == KeyCode::Char('n') {
                self.mode = Mode::Edit;
            }
            return Event::Keep;
        }
        if close {
            if self.dirty() {
                self.mode = Mode::Discard;
            } else {
                return Event::Close;
            }
            return Event::Keep;
        }
        if self.mode == Mode::View {
            return match key.code {
                KeyCode::Char('e') if self.writable() => {
                    self.mode = Mode::Edit;
                    Event::Keep
                }
                KeyCode::Char('s') => Event::Share,
                KeyCode::Char('g') => Event::Action(ActionKind::Gc),
                KeyCode::Char('r') => Event::Action(ActionKind::Recover),
                KeyCode::Char('x') => Event::Action(ActionKind::Export),
                KeyCode::Char('d') => Event::Action(ActionKind::Forget),
                KeyCode::Char('D') => Event::Action(ActionKind::DeleteRemote),
                _ => Event::Keep,
            };
        }
        if ctrl && key.code == KeyCode::Char('s') {
            if self.failed {
                return Event::Keep;
            }
            self.error = self.batch().is_none();
            if !self.error && self.dirty() {
                self.mode = Mode::Confirm;
            }
            return Event::Keep;
        }
        match key.code {
            KeyCode::Tab | KeyCode::Down => self.focus = (self.focus + 1) % 5,
            KeyCode::BackTab | KeyCode::Up => self.focus = (self.focus + 4) % 5,
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if self.focus == 4 => {
                self.fields.enabled = !self.fields.enabled;
            }
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right | KeyCode::Enter
                if self.focus == 2 =>
            {
                let index = self
                    .accounts
                    .iter()
                    .position(|a| a == &self.fields.account)
                    .unwrap_or(0);
                let next = if key.code == KeyCode::Left {
                    (index + self.accounts.len() - 1) % self.accounts.len()
                } else {
                    (index + 1) % self.accounts.len()
                };
                self.fields.account.clone_from(&self.accounts[next]);
            }
            KeyCode::Backspace => {
                if let Some(text) = self.text_mut() {
                    text.pop();
                }
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if (self.focus != 3 || c.is_ascii_digit())
                    && let Some(text) = self.text_mut()
                {
                    text.push(c);
                }
            }
            _ => {}
        }
        Event::Keep
    }
    fn text_mut(&mut self) -> Option<&mut String> {
        match self.focus {
            0 => Some(&mut self.fields.title),
            1 => Some(&mut self.fields.about),
            3 => Some(&mut self.fields.depth),
            _ => None,
        }
    }
}
#[cfg(test)]
#[path = "repo_card_tests.rs"]
mod tests;

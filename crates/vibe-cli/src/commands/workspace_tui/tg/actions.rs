#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#root");
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::DangerOutcome},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

#[path = "action_modals.rs"]
mod modals;
#[path = "action_picker.rs"]
mod picker;
#[path = "action_social.rs"]
mod social;
use modals::Form;
use picker::Picker;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Context {
    #[default]
    Provider,
    Account,
    Repo,
    Unbound,
}
#[derive(Clone, Default)]
pub struct Target {
    pub context: Context,
    pub account: Option<String>,
    pub repo: Option<String>,
    pub accounts: Vec<String>,
    pub account_ids: Vec<(String, String)>,
    pub is_default: bool,
    pub unbound_repos: Vec<String>,
    pub repo_enabled: bool,
}

/// Ephemeral PIN storage: deliberately neither Clone nor Debug; erased on close.
#[derive(PartialEq, Eq)]
pub struct SecretPin(Vec<u8>);
impl Default for SecretPin {
    fn default() -> Self {
        // Bounded editors never reallocate a secret-bearing input buffer.
        Self(Vec::with_capacity(2048))
    }
}
impl SecretPin {
    pub(super) fn expose(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
    fn push(&mut self, c: char) {
        let mut bytes = [0; 4];
        self.0
            .extend_from_slice(c.encode_utf8(&mut bytes).as_bytes());
        bytes.fill(0);
    }
    fn pop(&mut self) {
        while let Some(last) = self.0.last().copied() {
            let continuation = last & 0xc0 == 0x80;
            if let Some(byte) = self.0.last_mut() {
                *byte = 0;
            }
            self.0.pop();
            if !continuation {
                break;
            }
        }
    }
    fn masked(&self) -> String {
        "•".repeat(self.0.iter().filter(|b| **b & 0xc0 != 0x80).count())
    }
}
impl Drop for SecretPin {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}
impl From<String> for SecretPin {
    fn from(value: String) -> Self {
        Self(value.into_bytes())
    }
}

#[derive(PartialEq, Eq)]
pub enum PendingAction {
    Torrent(super::torrent_actions::Mutation),
    Login {
        phone: bool,
        alias: String,
        storage: String,
    },
    Default {
        account: String,
    },
    Status {
        account: String,
    },
    CheckAll {
        accounts: Vec<String>,
    },
    Rename {
        account: String,
        new: String,
    },
    Rebind {
        repo: String,
        account: String,
    },
    RebindAll {
        repos: Vec<String>,
        account: String,
    },
    CreateSpot {
        account: String,
    },
    Share {
        repo: String,
    },
    Toggle {
        repo: String,
        enabled: bool,
    },
    Info {
        repo: String,
    },
    SetPin {
        account: String,
        current: SecretPin,
        pin: SecretPin,
    },
    ClearPin {
        account: String,
        current: SecretPin,
    },
    Start {
        mode: String,
    },
    Stop,
    Remove {
        account: String,
        replacement: String,
        confirmed: bool,
    },
    Revoke {
        account: String,
        replacement: String,
        confirmed: bool,
    },
    Clear {
        confirmed: bool,
    },
    StopAll {
        confirmed: bool,
    },
}
impl std::fmt::Debug for PendingAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Account aliases and repository names can themselves contain private data.
        f.write_str("PendingAction(<redacted>)")
    }
}
pub enum Reply {
    Pass,
    Handled,
    Submit(PendingAction),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Login,
    Default,
    Status,
    CheckAll,
    Rename,
    Remove,
    Revoke,
    Rebind,
    RebindAll,
    Create,
    Share,
    Toggle,
    Info,
    Start,
    Stop,
    StopAll,
    Clear,
    Social,
    Pin,
}
impl Kind {
    fn label(self, l: UiLang) -> &'static str {
        match self {
            Self::Login => l.tr("Login", "Войти"),
            Self::Default => l.tr("Set default", "Сделать основной"),
            Self::Status => l.tr("Live status", "Проверить статус"),
            Self::CheckAll => l.tr("Check all accounts", "Проверить все аккаунты"),
            Self::Rename => l.tr("Rename", "Переименовать"),
            Self::Remove => l.tr("Remove locally", "Удалить локально"),
            Self::Revoke => l.tr("Revoke remotely", "Отозвать сессию"),
            Self::Rebind => l.tr("Rebind repository", "Привязать репозиторий"),
            Self::RebindAll => l.tr("Rebind all unbound", "Привязать все без аккаунта"),
            Self::Create => l.tr("Create Spot repository", "Создать репозиторий Spot"),
            Self::Share => l.tr("Share repository", "Поделиться репозиторием"),
            Self::Toggle => l.tr("Enable / disable", "Включить / выключить"),
            Self::Info => l.tr("Info & link", "Информация и ссылка"),
            Self::Start => l.tr("Daemon confirm mode", "Режим подтверждения демона"),
            Self::Stop => l.tr("Stop daemon", "Остановить демон"),
            Self::StopAll => l.tr("Stop all daemons", "Остановить все демоны"),
            Self::Clear => l.tr("Clear cache", "Очистить кэш"),
            Self::Social => l.tr("Convert social link", "Преобразовать ссылку"),
            Self::Pin => l.tr("Write-PIN", "PIN записи"),
        }
    }
}
fn kinds(target: &Target) -> &'static [Kind] {
    match target.context {
        Context::Provider => &[
            Kind::Login,
            Kind::CheckAll,
            Kind::Start,
            Kind::Stop,
            Kind::StopAll,
            Kind::Pin,
            Kind::Clear,
            Kind::Social,
        ],
        Context::Account => &[
            Kind::Default,
            Kind::Status,
            Kind::Rename,
            Kind::Create,
            Kind::Remove,
            Kind::Revoke,
        ],
        Context::Repo => &[Kind::Share, Kind::Rebind, Kind::Toggle, Kind::Info],
        Context::Unbound => &[Kind::RebindAll],
    }
}
#[derive(Default)]
enum State {
    #[default]
    Closed,
    Menu(usize, Target),
    Form(Form),
    Picker(Picker),
    Social(social::Social),
    Danger(PendingAction, super::danger::Prompt),
}
#[derive(Default)]
pub struct Overlay {
    state: State,
}
impl Overlay {
    pub fn active(&self) -> bool {
        !matches!(self.state, State::Closed)
    }
    pub fn handle(&mut self, key: KeyEvent, target: &Target, lang: UiLang) -> Reply {
        if key.kind == KeyEventKind::Release {
            return if self.active() {
                Reply::Handled
            } else {
                Reply::Pass
            };
        }
        if let State::Closed = self.state {
            let kind = match key.code {
                KeyCode::F(2) | KeyCode::Char('a') => {
                    self.state = State::Menu(0, target.clone());
                    return Reply::Handled;
                }
                KeyCode::Char('l') => Kind::Login,
                KeyCode::Char('d') => Kind::Default,
                KeyCode::Char('s') if target.context == Context::Repo => Kind::Share,
                KeyCode::Char('s') => Kind::Status,
                KeyCode::Char('S') => Kind::CheckAll,
                KeyCode::Char('n') => Kind::Rename,
                KeyCode::Char('x') => Kind::Remove,
                KeyCode::Char('X') if target.context == Context::Provider => Kind::StopAll,
                KeyCode::Char('X') => Kind::Revoke,
                KeyCode::Char('b') => Kind::Rebind,
                KeyCode::Char('f') => Kind::RebindAll,
                KeyCode::Char('c') => Kind::Create,
                KeyCode::Char('t') => Kind::Toggle,
                KeyCode::Char('i') => Kind::Info,
                KeyCode::Char('D' | 'm') => Kind::Start,
                KeyCode::Char('K') => Kind::Stop,
                KeyCode::F(8) if key.modifiers.is_empty() => Kind::Clear,
                KeyCode::Char('u') => Kind::Social,
                KeyCode::Char('P') => Kind::Pin,
                _ => return Reply::Pass,
            };
            if !kinds(target).contains(&kind) {
                return Reply::Pass;
            }
            return self.open(kind, target);
        }
        if let State::Danger(_, state) = &mut self.state {
            match state.keyboard.handle_key(key) {
                DangerOutcome::Pending => return Reply::Handled,
                DangerOutcome::Cancelled => {
                    self.state = State::Closed;
                    return Reply::Handled;
                }
                DangerOutcome::Confirmed => {
                    if let State::Danger(action, _) = std::mem::take(&mut self.state) {
                        return Reply::Submit(action);
                    }
                }
            }
        }
        if key.code == KeyCode::Esc {
            self.state = State::Closed;
            return Reply::Handled;
        }
        if let State::Menu(index, saved) = &mut self.state {
            let options = kinds(saved);
            match key.code {
                KeyCode::Up => *index = index.saturating_sub(1),
                KeyCode::Down => *index = (*index + 1).min(options.len().saturating_sub(1)),
                KeyCode::Enter => {
                    let kind = options[*index];
                    let saved = saved.clone();
                    return self.open(kind, &saved);
                }
                _ => {}
            }
            return Reply::Handled;
        }
        if let State::Picker(picker) = &self.state
            && let Some(target) = picker.pin_target(key)
        {
            self.state = State::Form(Form::new(Kind::Pin, &target));
            return Reply::Handled;
        }
        let reply = match &mut self.state {
            State::Form(form) => form.handle(key),
            State::Picker(picker) => picker.handle(key),
            State::Social(social) => {
                social.handle(key);
                Reply::Handled
            }
            _ => Reply::Handled,
        };
        if let Reply::Submit(action) = reply {
            return self.finish(action);
        }
        let _ = lang;
        reply
    }
    fn finish(&mut self, action: PendingAction) -> Reply {
        if matches!(
            action,
            PendingAction::Remove { .. }
                | PendingAction::Revoke { .. }
                | PendingAction::Clear { .. }
                | PendingAction::StopAll { .. }
        ) {
            self.state = State::Danger(action, super::danger::Prompt::new());
            Reply::Handled
        } else {
            self.state = State::Closed;
            Reply::Submit(action)
        }
    }
    fn open(&mut self, kind: Kind, target: &Target) -> Reply {
        if matches!(
            kind,
            Kind::Remove | Kind::Revoke | Kind::Rebind | Kind::RebindAll | Kind::Pin
        ) {
            if let Some(picker) = Picker::new(kind, target) {
                self.state = State::Picker(picker);
                return Reply::Handled;
            }
            if matches!(kind, Kind::Remove | Kind::Revoke)
                && let Some(account) = target.account.clone()
            {
                return self.finish(picker::removal(kind, account, String::new()));
            }
            return Reply::Handled;
        }
        let account = target.account.clone();
        let repo = target.repo.clone();
        let immediate = match kind {
            Kind::Create => account.map(|account| PendingAction::CreateSpot { account }),
            Kind::Share => repo.map(|repo| PendingAction::Share { repo }),
            Kind::Toggle => repo.map(|repo| PendingAction::Toggle {
                repo,
                enabled: !target.repo_enabled,
            }),
            Kind::Info => repo.map(|repo| PendingAction::Info { repo }),
            Kind::CheckAll => Some(PendingAction::CheckAll {
                accounts: target.accounts.clone(),
            }),
            Kind::Clear => Some(PendingAction::Clear { confirmed: true }),
            Kind::StopAll => Some(PendingAction::StopAll { confirmed: true }),
            _ => None,
        };
        if let Some(action) = immediate {
            return self.finish(action);
        }
        if kind == Kind::Social {
            self.state = State::Social(social::Social::default());
        } else {
            self.state = State::Form(Form::new(kind, target));
        }
        Reply::Handled
    }
    pub(super) fn mouse_danger(&mut self, prompt: u64, approve: bool) -> Option<PendingAction> {
        let State::Danger(_, state) = &self.state else {
            return None;
        };
        match state.mouse_action(prompt, approve) {
            DangerOutcome::Pending => None,
            DangerOutcome::Cancelled => {
                self.state = State::Closed;
                None
            }
            DangerOutcome::Confirmed => {
                if let State::Danger(action, _) = std::mem::take(&mut self.state) {
                    Some(action)
                } else {
                    None
                }
            }
        }
    }
    pub(super) fn draw_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
    ) {
        self.paint(area, buf, theme, lang, Some(hits));
    }
    #[cfg(test)]
    pub fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        self.paint(area, buf, theme, lang, None);
    }
    fn paint(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
    ) {
        match &self.state {
            State::Closed => {}
            State::Danger(action, state) => {
                super::danger::draw_impl(action, state, area, buf, theme, lang, hits)
            }
            State::Form(form) => form.draw(area, buf, theme, lang, hits),
            State::Picker(picker) => picker.draw(area, buf, theme, lang),
            State::Social(social) => social.draw(area, buf, theme, lang),
            State::Menu(index, target) => {
                modals::draw_lines(
                    true,
                    lang.tr("Actions", "Действия"),
                    &kinds(target)
                        .iter()
                        .map(|k| k.label(lang).to_owned())
                        .collect::<Vec<_>>(),
                    *index,
                    area,
                    buf,
                    theme,
                    lang,
                );
            }
        }
    }
}
#[cfg(test)]
#[path = "action_tests.rs"]
mod tests;

impl super::TgState {
    pub(crate) fn mouse_danger(&mut self, prompt: u64, approve: bool) -> Option<PendingAction> {
        if self.torrent_modal.active() {
            return self.torrent_modal.mouse_danger(prompt, approve);
        }
        self.overlay.mouse_danger(prompt, approve)
    }
}

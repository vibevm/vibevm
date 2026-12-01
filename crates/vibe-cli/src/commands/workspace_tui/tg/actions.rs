use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{DangerModalState, DangerOutcome, Window},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Default)]
pub struct Target {
    pub account: Option<String>,
    pub repo: Option<String>,
    pub accounts: Vec<String>,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingAction {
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
    Rename {
        account: String,
        new: String,
    },
    Rebind {
        repo: String,
        account: String,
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
    Rename,
    Remove,
    Revoke,
    Rebind,
    Start,
    Stop,
    StopAll,
    Clear,
    Social,
}
const KINDS: [Kind; 12] = [
    Kind::Login,
    Kind::Default,
    Kind::Status,
    Kind::Rename,
    Kind::Remove,
    Kind::Revoke,
    Kind::Rebind,
    Kind::Start,
    Kind::Stop,
    Kind::StopAll,
    Kind::Clear,
    Kind::Social,
];
impl Kind {
    fn label(self, l: UiLang) -> &'static str {
        match self {
            Self::Login => l.tr("Login", "Войти"),
            Self::Default => l.tr("Set default", "Сделать основной"),
            Self::Status => l.tr("Live status", "Проверить статус"),
            Self::Rename => l.tr("Rename", "Переименовать"),
            Self::Remove => l.tr("Remove locally", "Удалить локально"),
            Self::Revoke => l.tr("Revoke remotely", "Отозвать сессию"),
            Self::Rebind => l.tr("Rebind repository", "Привязать репозиторий"),
            Self::Start => l.tr("Start daemon", "Запустить демон"),
            Self::Stop => l.tr("Stop daemon", "Остановить демон"),
            Self::StopAll => l.tr("Stop all daemons", "Остановить все демоны"),
            Self::Clear => l.tr("Clear cache", "Очистить кэш"),
            Self::Social => l.tr("Convert social link", "Преобразовать ссылку"),
        }
    }
}
struct Form {
    kind: Kind,
    target: Target,
    focus: usize,
    text: String,
    choice: usize,
    storage: usize,
    result: Option<String>,
    error: bool,
}
#[derive(Default)]
enum State {
    #[default]
    Closed,
    Menu(usize),
    Form(Form),
    Danger(PendingAction, DangerModalState),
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
                    self.state = State::Menu(0);
                    return Reply::Handled;
                }
                KeyCode::Char('l') => Kind::Login,
                KeyCode::Char('d') => Kind::Default,
                KeyCode::Char('s') => Kind::Status,
                KeyCode::Char('n') => Kind::Rename,
                KeyCode::Char('x') => Kind::Remove,
                KeyCode::Char('X') => Kind::Revoke,
                KeyCode::Char('b') => Kind::Rebind,
                KeyCode::Char('D') => Kind::Start,
                KeyCode::Char('K') => Kind::Stop,
                KeyCode::Char('C') => Kind::Clear,
                KeyCode::Char('u') => Kind::Social,
                _ => return Reply::Pass,
            };
            return self.open(kind, target);
        }
        if let State::Danger(action, state) = &mut self.state {
            return match state.handle_key(key) {
                DangerOutcome::Pending => Reply::Handled,
                DangerOutcome::Cancelled => {
                    self.state = State::Closed;
                    Reply::Handled
                }
                DangerOutcome::Confirmed => {
                    let action = action.clone();
                    self.state = State::Closed;
                    Reply::Submit(action)
                }
            };
        }
        if key.code == KeyCode::Esc {
            self.state = State::Closed;
            return Reply::Handled;
        }
        if let State::Menu(index) = &mut self.state {
            match key.code {
                KeyCode::Up => *index = index.saturating_sub(1),
                KeyCode::Down => *index = (*index + 1).min(KINDS.len() - 1),
                KeyCode::Enter => {
                    let kind = KINDS[*index];
                    return self.open(kind, target);
                }
                _ => {}
            }
            return Reply::Handled;
        }
        let State::Form(f) = &mut self.state else {
            return Reply::Handled;
        };
        let count = match f.kind {
            Kind::Login => 3,
            Kind::Stop => 1,
            _ => 1,
        };
        match key.code {
            KeyCode::Up | KeyCode::BackTab => f.focus = f.focus.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => f.focus = (f.focus + 1).min(count - 1),
            KeyCode::Enter => {
                if f.kind == Kind::Social {
                    f.result = Some(
                        match vibe_registry::spot::social::convert_to_social_telegram_link(&f.text)
                        {
                            Some(r) if r.private_invite => lang
                                .tr("<private invite hidden>", "<закрытое приглашение скрыто>")
                                .to_owned(),
                            Some(r)
                                if r.social_link.split('-').any(|p| {
                                    p.len() >= 7 && p.bytes().all(|b| b.is_ascii_digit())
                                }) =>
                            {
                                lang.tr("<numeric link hidden>", "<числовая ссылка скрыта>")
                                    .into()
                            }
                            Some(r) => r.social_link,
                            None => lang
                                .tr("Invalid Telegram link", "Неверная ссылка Telegram")
                                .to_owned(),
                        },
                    );
                    return Reply::Handled;
                }
                let a = f.target.account.clone().filter(|s| !s.is_empty());
                let action = match f.kind {
                    Kind::Login => Some(PendingAction::Login {
                        phone: f.choice == 1,
                        alias: f.text.trim().into(),
                        storage: ["auto", "keyring", "file"][f.storage].into(),
                    }),
                    Kind::Default => a.map(|account| PendingAction::Default { account }),
                    Kind::Status => a.map(|account| PendingAction::Status { account }),
                    Kind::Rename if !f.text.trim().is_empty() => {
                        a.map(|account| PendingAction::Rename {
                            account,
                            new: f.text.trim().into(),
                        })
                    }
                    Kind::Rebind
                        if f.text.trim() == "default"
                            || f.target.accounts.iter().any(|a| a == f.text.trim()) =>
                    {
                        f.target.repo.clone().map(|repo| PendingAction::Rebind {
                            repo,
                            account: f.text.trim().into(),
                        })
                    }
                    Kind::Start => Some(PendingAction::Start {
                        mode: ["auto", "tty", "gui", "deny-all"][f.choice].into(),
                    }),
                    Kind::Stop if f.choice == 0 => Some(PendingAction::Stop),
                    Kind::Stop => Some(PendingAction::StopAll { confirmed: true }),
                    Kind::Remove => a.map(|account| PendingAction::Remove {
                        account,
                        replacement: f.text.trim().into(),
                        confirmed: true,
                    }),
                    Kind::Revoke => a.map(|account| PendingAction::Revoke {
                        account,
                        replacement: f.text.trim().into(),
                        confirmed: true,
                    }),
                    Kind::Clear => Some(PendingAction::Clear { confirmed: true }),
                    Kind::StopAll => Some(PendingAction::StopAll { confirmed: true }),
                    _ => None,
                };
                if let Some(action) = action {
                    if matches!(
                        action,
                        PendingAction::Remove { .. }
                            | PendingAction::Revoke { .. }
                            | PendingAction::Clear { .. }
                            | PendingAction::StopAll { .. }
                    ) {
                        self.state = State::Danger(action, DangerModalState::new());
                        return Reply::Handled;
                    }
                    self.state = State::Closed;
                    return Reply::Submit(action);
                }
                f.error = true;
            }
            code => {
                let text_field = matches!(f.kind, Kind::Rename | Kind::Rebind | Kind::Social)
                    || (f.kind == Kind::Login && f.focus == 1);
                if text_field {
                    match code {
                        KeyCode::Backspace => {
                            f.text.pop();
                            f.result = None;
                        }
                        KeyCode::Char(c)
                            if !c.is_control()
                                && !key
                                    .modifiers
                                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                        {
                            f.text.push(c);
                            f.result = None;
                        }
                        _ => {}
                    }
                } else if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')) {
                    if f.kind == Kind::Stop && f.focus == 0 {
                        f.choice = 1 - f.choice;
                    } else if f.kind == Kind::Login && f.focus == 2 {
                        f.storage = (f.storage + 1) % 3;
                    } else if matches!(f.kind, Kind::Login | Kind::Start) {
                        f.choice = (f.choice + 1) % if f.kind == Kind::Login { 2 } else { 4 };
                    } else if matches!(f.kind, Kind::Remove | Kind::Revoke) {
                        let options: Vec<_> = f
                            .target
                            .accounts
                            .iter()
                            .filter(|a| Some(*a) != f.target.account.as_ref())
                            .collect();
                        if f.target.is_default && !options.is_empty() {
                            f.choice = (f.choice + 1) % options.len();
                            f.text = options[f.choice].clone();
                        }
                    }
                }
                f.error = false;
            }
        }
        Reply::Handled
    }
    fn open(&mut self, kind: Kind, target: &Target) -> Reply {
        if matches!(
            kind,
            Kind::Default | Kind::Status | Kind::Rename | Kind::Remove | Kind::Revoke
        ) && target.account.is_none()
            || kind == Kind::Rebind && target.repo.is_none()
        {
            return Reply::Handled;
        }
        if matches!(kind, Kind::Clear | Kind::StopAll) {
            let action = if kind == Kind::Clear {
                PendingAction::Clear { confirmed: true }
            } else {
                PendingAction::StopAll { confirmed: true }
            };
            self.state = State::Danger(action, DangerModalState::new());
            return Reply::Handled;
        }
        self.state = State::Form(Form {
            kind,
            target: target.clone(),
            focus: 0,
            text: if matches!(kind, Kind::Remove | Kind::Revoke) && target.is_default {
                target
                    .accounts
                    .iter()
                    .find(|a| Some(*a) != target.account.as_ref())
                    .cloned()
                    .unwrap_or_default()
            } else {
                String::new()
            },
            choice: 0,
            storage: 0,
            result: None,
            error: false,
        });
        Reply::Handled
    }
    pub fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let (title, lines, focus) = match &self.state {
            State::Closed => return,
            State::Danger(action, state) => {
                super::danger::draw(action, state, area, buf, theme, lang);
                return;
            }
            State::Menu(i) => (
                lang.tr("Actions", "Действия"),
                KINDS
                    .iter()
                    .map(|k| k.label(lang).to_owned())
                    .collect::<Vec<_>>(),
                *i,
            ),
            State::Form(f) => {
                let lines = match f.kind {
                    Kind::Login => vec![
                        format!(
                            "{}: {}",
                            lang.tr("Method", "Способ"),
                            ["QR", lang.tr("Phone", "Телефон")][f.choice]
                        ),
                        format!(
                            "{}: {}",
                            lang.tr("Alias (optional)", "Псевдоним (необязательно)"),
                            super::data::label(&f.text)
                        ),
                        format!(
                            "{}: {}",
                            lang.tr("Storage", "Хранилище"),
                            [
                                lang.tr("Auto", "Авто"),
                                lang.tr("OS keyring", "Хранилище ОС"),
                                lang.tr("File", "Файл")
                            ][f.storage]
                        ),
                    ],
                    Kind::Start => vec![format!(
                        "{}: {}",
                        lang.tr("Confirm mode", "Режим подтверждения"),
                        ["auto", "tty", "gui", "deny-all"][f.choice]
                    )],
                    Kind::Remove | Kind::Revoke => vec![format!(
                        "{}: {}",
                        lang.tr("Replacement default (←/→)", "Новая основная (←/→)"),
                        if f.text.is_empty() {
                            lang.tr("None required", "Не требуется").into()
                        } else {
                            super::data::label(&f.text)
                        }
                    )],
                    Kind::Stop => vec![if f.choice == 0 {
                        lang.tr("Stop this daemon", "Остановить этот демон").into()
                    } else {
                        lang.tr(
                            "Force-stop all daemons",
                            "Принудительно остановить все демоны",
                        )
                        .into()
                    }],
                    Kind::Clear | Kind::StopAll => Vec::new(),
                    Kind::Social => vec![
                        format!("URL: {}", "*".repeat(f.text.chars().count())),
                        format!(
                            "{}: {}",
                            lang.tr("Result", "Результат"),
                            f.result.as_deref().unwrap_or("")
                        ),
                    ],
                    Kind::Rename | Kind::Rebind => vec![format!(
                        "{}: {}",
                        lang.tr("Account alias", "Псевдоним аккаунта"),
                        super::data::label(&f.text)
                    )],
                    _ => vec![lang.tr("Enter to continue", "Enter для продолжения").into()],
                };
                (f.kind.label(lang), lines, f.focus)
            }
        };
        let inner = Window::centered(
            area,
            buf,
            Line::styled(format!(" {title} "), theme.title()),
            area.width.min(76),
            area.height.min((lines.len() as u16).saturating_add(4)),
            theme,
        );
        for (i, line) in lines
            .iter()
            .enumerate()
            .take(inner.height.saturating_sub(1) as usize)
        {
            buf.set_stringn(
                inner.x,
                inner.y + i as u16,
                format!("{} {line}", if i == focus { ">" } else { " " }),
                inner.width as usize,
                if i == focus {
                    theme.selection()
                } else {
                    theme.text()
                },
            );
        }
        if inner.height > 0 {
            let error = matches!(&self.state, State::Form(f) if f.error);
            let hint = if error {
                lang.tr(
                    "Selection or confirmation required",
                    "Требуется выбор или подтверждение",
                )
            } else {
                lang.tr(
                    "Enter: submit · Esc: cancel",
                    "Enter: подтвердить · Esc: отмена",
                )
            };
            buf.set_stringn(
                inner.x,
                inner.y + inner.height - 1,
                hint,
                inner.width as usize,
                theme.text(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }
    #[test]
    fn login_captures_global_shortcuts_in_both_languages() {
        for lang in [UiLang::En, UiLang::Ru] {
            let mut overlay = Overlay::default();
            let target = Target::default();
            assert!(matches!(
                overlay.handle(key(KeyCode::Char('a')), &target, lang),
                Reply::Handled
            ));
            assert!(matches!(
                overlay.handle(key(KeyCode::Enter), &target, lang),
                Reply::Handled
            ));
            overlay.handle(key(KeyCode::Tab), &target, lang);
            for c in "ql123".chars() {
                assert!(matches!(
                    overlay.handle(key(KeyCode::Char(c)), &target, lang),
                    Reply::Handled
                ));
            }
            assert!(
                matches!(overlay.handle(key(KeyCode::Enter), &target, lang), Reply::Submit(PendingAction::Login { alias, .. }) if alias == "ql123")
            );
        }
    }
    #[test]
    fn social_conversion_hides_private_result() {
        for lang in [UiLang::En, UiLang::Ru] {
            let mut overlay = Overlay::default();
            let target = Target::default();
            overlay.handle(key(KeyCode::Char('u')), &target, lang);
            for c in "https://t.me/+SECRET".chars() {
                overlay.handle(key(KeyCode::Char(c)), &target, lang);
            }
            overlay.handle(key(KeyCode::Enter), &target, lang);
            if let State::Form(f) = &overlay.state {
                assert!(!f.result.as_deref().unwrap_or("").contains("SECRET"));
            } else {
                panic!("expected form");
            }
        }
    }
}

#[cfg(test)]
#[path = "action_tests.rs"]
mod destructive_tests;

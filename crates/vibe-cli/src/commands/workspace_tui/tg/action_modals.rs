use super::*;
use crate::commands::tree::tui::ui::{SegmentedSwitch, Window};
use ratatui_core::text::Line;
use ratatui_crossterm::crossterm::event::KeyModifiers;

pub(super) struct Form {
    kind: Kind,
    target: Target,
    focus: usize,
    text: String,
    choice: SegmentedSwitch,
    storage: usize,
    current: SecretPin,
    pin: SecretPin,
    confirm: SecretPin,
    error: bool,
}
impl Form {
    pub(super) fn new(kind: Kind, target: &Target) -> Self {
        let options: &[&str] = match kind {
            Kind::Login => &["QR", "Phone"],
            Kind::Start => &["Auto", "GUI", "TTY", "Deny-All"],
            Kind::Stop => &["This daemon", "All daemons"],
            Kind::Pin => &["Set / rotate", "Clear"],
            _ => &[],
        };
        Self {
            kind,
            target: target.clone(),
            focus: 0,
            text: String::new(),
            choice: SegmentedSwitch::new(options.iter().map(|s| (*s).into()).collect())
                .focused(true),
            storage: 0,
            current: SecretPin::default(),
            pin: SecretPin::default(),
            confirm: SecretPin::default(),
            error: false,
        }
    }
    pub(super) fn handle(&mut self, key: KeyEvent) -> Reply {
        let count = match self.kind {
            Kind::Login => 3,
            Kind::Pin if self.choice.active() == 0 => 4,
            Kind::Pin => 2,
            _ => 1,
        };
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.focus = self.focus.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => self.focus = (self.focus + 1).min(count - 1),
            KeyCode::Enter => {
                let a = self.target.account.clone().filter(|a| !a.is_empty());
                let action = match self.kind {
                    Kind::Login => Some(PendingAction::Login {
                        phone: self.choice.active() == 1,
                        alias: self.text.trim().into(),
                        storage: ["auto", "keyring", "file"][self.storage].into(),
                    }),
                    Kind::Default => a.map(|account| PendingAction::Default { account }),
                    Kind::Status => a.map(|account| PendingAction::Status { account }),
                    Kind::Rename if !self.text.trim().is_empty() => {
                        a.map(|account| PendingAction::Rename {
                            account,
                            new: self.text.trim().into(),
                        })
                    }
                    Kind::Start => Some(PendingAction::Start {
                        mode: ["auto", "gui", "tty", "deny-all"][self.choice.active()].into(),
                    }),
                    Kind::Stop if self.choice.active() == 0 => Some(PendingAction::Stop),
                    Kind::Stop => Some(PendingAction::StopAll { confirmed: true }),
                    Kind::Pin if self.choice.active() == 1 => {
                        a.map(|account| PendingAction::ClearPin {
                            account,
                            current: std::mem::take(&mut self.current),
                        })
                    }
                    Kind::Pin if !self.pin.0.is_empty() && self.pin == self.confirm => {
                        a.map(|account| PendingAction::SetPin {
                            account,
                            current: std::mem::take(&mut self.current),
                            pin: std::mem::take(&mut self.pin),
                        })
                    }
                    _ => None,
                };
                if let Some(action) = action {
                    return Reply::Submit(action);
                }
                self.error = true;
            }
            _ => {
                self.error = false;
                if self.focus == 0 && self.choice.handle_key(key) {
                    // Do not retain a newly typed PIN after switching to Clear.
                    if self.kind == Kind::Pin {
                        self.pin = SecretPin::default();
                        self.confirm = SecretPin::default();
                    }
                    return Reply::Handled;
                }
                if self.kind == Kind::Login && self.focus == 2 {
                    match key.code {
                        KeyCode::Left => self.storage = (self.storage + 2) % 3,
                        KeyCode::Right | KeyCode::Char(' ') => {
                            self.storage = (self.storage + 1) % 3
                        }
                        _ => {}
                    }
                } else if self.kind == Kind::Pin && self.focus > 0 {
                    let secret = match self.focus {
                        1 => &mut self.current,
                        2 => &mut self.pin,
                        _ => &mut self.confirm,
                    };
                    match key.code {
                        KeyCode::Backspace => secret.pop(),
                        KeyCode::Char(c)
                            if !c.is_control()
                                && !key
                                    .modifiers
                                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                                && secret.0.len() + c.len_utf8() <= 256 =>
                        {
                            secret.push(c)
                        }
                        _ => {}
                    }
                } else if self.kind == Kind::Rename || self.kind == Kind::Login && self.focus == 1 {
                    match key.code {
                        KeyCode::Backspace => {
                            self.text.pop();
                        }
                        KeyCode::Char(c)
                            if !c.is_control()
                                && !key
                                    .modifiers
                                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                                && self.text.len() < 128 =>
                        {
                            self.text.push(c)
                        }
                        _ => {}
                    }
                }
            }
        }
        Reply::Handled
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let mut lines = match self.kind {
            Kind::Login => vec![
                String::new(),
                format!(
                    "{}: {}",
                    lang.tr("Alias (optional)", "Псевдоним (необязательно)"),
                    super::super::data::label(&self.text)
                ),
                format!(
                    "{}: {}",
                    lang.tr("Storage", "Хранилище"),
                    ["Auto", "Keyring", "File"][self.storage]
                ),
            ],
            Kind::Start => vec![
                String::new(),
                [
                    lang.tr(
                        "Choose GUI or in-band terminal automatically",
                        "Автоматический выбор GUI или терминала",
                    ),
                    lang.tr(
                        "Require desktop confirmation",
                        "Подтверждать на рабочем столе",
                    ),
                    lang.tr(
                        "Require in-band terminal confirmation",
                        "Подтверждать в терминале",
                    ),
                    lang.tr("Reject all writes", "Запретить любые записи"),
                ][self.choice.active()]
                .into(),
            ],
            Kind::Stop => vec![String::new()],
            Kind::Pin => {
                let mut lines = vec![
                    String::new(),
                    format!(
                        "{}: {}",
                        lang.tr(
                            "Current PIN (blank if unset)",
                            "Текущий PIN (пусто, если не задан)"
                        ),
                        self.current.masked()
                    ),
                ];
                if self.choice.active() == 0 {
                    lines.extend([
                        format!("{}: {}", lang.tr("New PIN", "Новый PIN"), self.pin.masked()),
                        format!(
                            "{}: {}",
                            lang.tr("Confirm PIN", "Повторите PIN"),
                            self.confirm.masked()
                        ),
                    ]);
                }
                lines
            }
            Kind::Rename => vec![format!(
                "{}: {}",
                lang.tr("New alias", "Новый псевдоним"),
                super::super::data::label(&self.text)
            )],
            _ => vec![lang.tr("Enter to continue", "Enter для продолжения").into()],
        };
        if self.error {
            lines.push(
                lang.tr(
                    "PINs must match and be nonempty / selection required",
                    "PIN должны совпадать и быть непустыми / требуется выбор",
                )
                .into(),
            );
        }
        let inner = draw_lines(
            self.kind.label(lang),
            &lines,
            self.focus,
            area,
            buf,
            theme,
            lang,
        );
        if matches!(
            self.kind,
            Kind::Login | Kind::Start | Kind::Stop | Kind::Pin
        ) {
            let options: Vec<String> = match self.kind {
                Kind::Login => vec!["QR".into(), lang.tr("Phone", "Телефон").into()],
                Kind::Start => vec![
                    lang.tr("Auto", "Авто").into(),
                    "GUI".into(),
                    "TTY".into(),
                    lang.tr("Deny-All", "Запретить").into(),
                ],
                Kind::Stop => vec![
                    lang.tr("This daemon", "Этот демон").into(),
                    lang.tr("All daemons", "Все демоны").into(),
                ],
                _ => vec![
                    lang.tr("Set / rotate", "Задать / сменить").into(),
                    lang.tr("Clear", "Удалить").into(),
                ],
            };
            let mut choice = SegmentedSwitch::new(options).focused(self.focus == 0);
            choice.set_active(self.choice.active());
            choice.render(
                Rect::new(inner.x, inner.y, inner.width, inner.height.min(1)),
                buf,
                theme,
            );
        }
    }
}
/// Scrolls long account lists so the selected radio remains visible at 80×24.
pub(super) fn draw_lines(
    title: &str,
    lines: &[String],
    focus: usize,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) -> Rect {
    let inner = Window::centered(
        area,
        buf,
        Line::styled(format!(" {title} "), theme.title()),
        area.width.min(90),
        area.height.min((lines.len() as u16).saturating_add(5)),
        theme,
    );
    let visible = inner.height.saturating_sub(1) as usize;
    let offset = focus.saturating_add(1).saturating_sub(visible);
    for (i, line) in lines.iter().enumerate().skip(offset).take(visible) {
        buf.set_stringn(
            inner.x,
            inner.y + (i - offset) as u16,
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
        buf.set_stringn(
            inner.x,
            inner.y + inner.height - 1,
            lang.tr(
                "↑/↓ select · Enter submit · Esc cancel",
                "↑/↓ выбор · Enter подтвердить · Esc отмена",
            ),
            inner.width as usize,
            theme.text(),
        );
    }
    inner
}

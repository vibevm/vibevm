#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{
    SegmentedSwitch,
    hit_map::{HitMap, HitTarget},
    system::{
        form::FormField,
        hint_bar::{HintBar, HintEntry},
        modal::*,
    },
};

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
    pub(super) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: Option<&mut HitMap>,
    ) {
        let mut blocks = Vec::new();
        let active = self.choice.active();
        let alias = super::super::data::label(&self.text);
        let current = self.current.masked();
        let pin = self.pin.masked();
        let confirm = self.confirm.masked();
        let account = self.target.account.as_ref().is_some_and(|s| !s.is_empty());
        let mut enabled = account;
        let field = |label, value, index| FormField {
            label,
            value,
            placeholder: "",
            caption: None,
            focused: self.focus == index,
            enabled: true,
        };
        let submit = match self.kind {
            Kind::Login => {
                enabled = true;
                blocks.push(ModalBlock::RadioRow {
                    options: vec![
                        ("QR", active == 0),
                        (lang.tr("Phone", "Телефон"), active == 1),
                    ],
                    caption: None,
                });
                blocks.push(ModalBlock::Fields(vec![
                    field(
                        lang.tr("Alias (optional)", "Псевдоним (необязательно)"),
                        &alias,
                        1,
                    ),
                    field(
                        lang.tr("Storage", "Хранилище"),
                        [
                            lang.tr("Auto", "Авто"),
                            lang.tr("Keyring", "Хранилище ключей"),
                            lang.tr("File", "Файл"),
                        ][self.storage],
                        2,
                    ),
                ]));
                lang.tr("Log in to Telegram", "Войти в Telegram")
            }
            Kind::Start => {
                enabled = true;
                blocks.push(ModalBlock::RadioRow {
                    options: vec![
                        (lang.tr("Auto", "Авто"), active == 0),
                        ("GUI", active == 1),
                        ("TTY", active == 2),
                        (lang.tr("Deny-All", "Запретить"), active == 3),
                    ],
                    caption: Some(
                        [
                            lang.tr(
                                "Choose GUI or terminal automatically",
                                "Автоматический выбор GUI или терминала",
                            ),
                            lang.tr(
                                "Require desktop confirmation",
                                "Подтверждать на рабочем столе",
                            ),
                            lang.tr("Require terminal confirmation", "Подтверждать в терминале"),
                            lang.tr("Reject all writes", "Запретить любые записи"),
                        ][active],
                    ),
                });
                lang.tr("Start daemon", "Запустить службу")
            }
            Kind::Stop => {
                enabled = true;
                blocks.push(ModalBlock::RadioRow {
                    options: vec![
                        (lang.tr("This daemon", "Эта служба"), active == 0),
                        (lang.tr("All daemons", "Все службы"), active == 1),
                    ],
                    caption: None,
                });
                if active == 0 {
                    lang.tr("Stop daemon", "Остановить службу")
                } else {
                    lang.tr("Review shutdown", "Проверить остановку")
                }
            }
            Kind::Pin => {
                blocks.push(ModalBlock::RadioRow {
                    options: vec![
                        (lang.tr("Set / rotate", "Задать / сменить"), active == 0),
                        (lang.tr("Clear", "Удалить"), active == 1),
                    ],
                    caption: None,
                });
                let mut fields = vec![field(
                    lang.tr(
                        "Current PIN (blank if unset)",
                        "Текущий PIN (пусто, если не задан)",
                    ),
                    &current,
                    1,
                )];
                if active == 0 {
                    enabled &= !self.pin.0.is_empty() && self.pin == self.confirm;
                    fields.extend([
                        field(lang.tr("New PIN", "Новый PIN"), &pin, 2),
                        field(lang.tr("Confirm PIN", "Повторите PIN"), &confirm, 3),
                    ]);
                }
                blocks.push(ModalBlock::Fields(fields));
                if active == 0 {
                    lang.tr("Set PIN", "Задать PIN")
                } else {
                    lang.tr("Clear PIN", "Удалить PIN")
                }
            }
            Kind::Rename => {
                enabled &= !self.text.trim().is_empty();
                blocks.push(ModalBlock::Fields(vec![field(
                    lang.tr("New alias", "Новый псевдоним"),
                    &alias,
                    0,
                )]));
                lang.tr("Rename account", "Переименовать аккаунт")
            }
            _ => {
                blocks.push(ModalBlock::Paragraph(self.kind.label(lang)));
                self.kind.label(lang)
            }
        };
        if self.error {
            blocks.push(ModalBlock::Warning(lang.tr(
                "Check required fields and PIN match",
                "Проверьте поля и совпадение PIN",
            )));
        }
        let cancel = lang.tr("Cancel", "Отмена");
        let mut hints = vec![hint("Enter", submit), hint("Esc", cancel)];
        if matches!(self.kind, Kind::Login | Kind::Pin) {
            hints.push(hint("Tab", lang.tr("Field", "Поле")));
        }
        if matches!(
            self.kind,
            Kind::Login | Kind::Pin | Kind::Start | Kind::Stop
        ) {
            hints.push(hint("←/→", lang.tr("Choose", "Выбор")));
        }
        HintBar::gate_submit(&mut hints, "Enter", enabled);
        let layout = Modal::paint(
            area,
            &ModalSpec {
                kind: if matches!(self.kind, Kind::Status | Kind::Default) {
                    ModalKind::Confirm
                } else {
                    ModalKind::Form
                },
                title: self.kind.label(lang),
                blocks,
                buttons: vec![
                    ModalButton {
                        label: cancel,
                        destructive: false,
                        enabled: true,
                    },
                    ModalButton {
                        label: submit,
                        destructive: false,
                        enabled,
                    },
                ],
                focused_button: 1,
                max_width: 90,
                max_height: area.height,
                hint_entries: hints,
            },
            theme,
            buf,
        );
        if let Some(hits) = hits {
            for (rect, key) in layout
                .buttons
                .into_iter()
                .zip([KeyCode::Esc, KeyCode::Enter])
            {
                if !rect.is_empty() {
                    hits.push(rect, HitTarget::Key(key, KeyModifiers::NONE));
                }
            }
        }
    }
}
fn hint<'a>(key: &'a str, label: &'a str) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority: 0,
        is_help: false,
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_lines(
    menu: bool,
    title: &str,
    lines: &[String],
    focus: usize,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    let block = if menu {
        ModalBlock::MenuItems(
            lines
                .iter()
                .enumerate()
                .map(|(i, label)| MenuItem {
                    group: None,
                    label,
                    key: "",
                    danger: false,
                    active: i == focus,
                })
                .collect(),
        )
    } else {
        ModalBlock::ListRows(
            lines
                .iter()
                .enumerate()
                .map(|(i, label)| ListRow {
                    label,
                    active: i == focus,
                })
                .collect(),
        )
    };
    Modal::paint(
        area,
        &ModalSpec {
            kind: if menu {
                ModalKind::Menu
            } else {
                ModalKind::List
            },
            title,
            blocks: vec![block],
            buttons: vec![],
            focused_button: 0,
            max_width: 90,
            max_height: area.height,
            hint_entries: vec![
                hint("Enter", lang.tr("Select", "Выбрать")),
                hint("Esc", lang.tr("Cancel", "Отмена")),
                hint("↑/↓", lang.tr("Move", "Выбор")),
            ],
        },
        theme,
        buf,
    );
}

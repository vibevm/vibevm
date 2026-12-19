#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::SegmentedSwitch;
use ratatui_crossterm::crossterm::event::KeyModifiers;
use vibe_registry::spot::social::{convert_to_social_telegram_link, normalize_social_spot_url};

pub(super) struct Social {
    input: SecretPin,
    direction: SegmentedSwitch,
    output: Option<String>,
    private: bool,
}
impl Default for Social {
    fn default() -> Self {
        Self {
            input: SecretPin::default(),
            direction: SegmentedSwitch::new(vec![
                "t.me → Social text".into(),
                "Social text → t.me".into(),
            ])
            .focused(true),
            output: None,
            private: false,
        }
    }
}
impl Social {
    pub(super) fn handle(&mut self, key: KeyEvent) {
        if matches!(
            key.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab
        ) {
            if key.code == KeyCode::Tab {
                self.direction.next();
            } else if key.code == KeyCode::BackTab {
                self.direction.prev();
            } else {
                self.direction.handle_key(key);
            }
            self.convert();
            return;
        }
        match key.code {
            KeyCode::Backspace => {
                if self.private {
                    self.private = false;
                    self.input = SecretPin::default();
                } else {
                    self.input.pop();
                }
            }
            KeyCode::Char(c)
                if !self.private
                    && !c.is_control()
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && self.input.0.len() + c.len_utf8() <= 2048 =>
            {
                self.input.push(c)
            }
            _ => {}
        }
        self.convert();
    }
    fn convert(&mut self) {
        self.output = None;
        if self.private {
            return;
        }
        // Stop accepting input at the invite marker, before any hash is entered.
        let raw = self.input.expose().trim_ascii();
        let lower = raw.to_ascii_lowercase();
        if [
            "t.me/+",
            "telegram.me/+",
            "t.me/joinchat/",
            "telegram.me/joinchat/",
            "tg://join?invite=",
            "spot-telegram-i-",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
        {
            self.input = SecretPin::default();
            self.private = true;
            return;
        }
        let Some(conversion) = convert_to_social_telegram_link(raw) else {
            return;
        };
        if conversion.private_invite {
            self.input = SecretPin::default();
            self.private = true;
            return;
        }
        if conversion
            .social_link
            .split('-')
            .any(|p| p.len() >= 7 && p.bytes().all(|b| b.is_ascii_digit()))
        {
            return;
        }
        self.output = if self.direction.active() == 0 {
            Some(conversion.social_link)
        } else if raw.starts_with("spot-telegram-") {
            normalize_social_spot_url(raw)
        } else {
            None
        };
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let status = if self.private {
            lang.tr(
                "Warning: private invite hidden and discarded",
                "Внимание: закрытое приглашение скрыто и удалено",
            )
        } else if self.output.is_some() {
            lang.tr(
                "✓ Valid · offline conversion",
                "✓ Верно · преобразование без сети",
            )
        } else {
            lang.tr("— Enter a public link", "— Введите публичную ссылку")
        };
        use crate::commands::tree::tui::ui::system::{
            form::FormField, hint_bar::HintEntry, modal::*,
        };
        let masked = self.input.masked();
        let direction = if self.direction.active() == 0 {
            lang.tr("t.me → Social text", "t.me → Социальный текст")
        } else {
            lang.tr("Social text → t.me", "Социальный текст → t.me")
        };
        Modal::paint(
            area,
            &ModalSpec {
                kind: ModalKind::Form,
                title: lang.tr("Social-link workshop", "Мастерская социальных ссылок"),
                blocks: vec![
                    ModalBlock::Heading(direction),
                    ModalBlock::Fields(vec![FormField {
                        label: lang.tr("Input (masked)", "Ввод (скрыт)"),
                        value: &masked,
                        placeholder: "",
                        caption: Some(status),
                        focused: true,
                        enabled: true,
                    }]),
                    ModalBlock::KeyValue(vec![(
                        lang.tr("Output", "Результат"),
                        self.output.as_deref().unwrap_or(""),
                    )]),
                    ModalBlock::Note(lang.tr(
                        "Private invites are not retained; Backspace resets",
                        "Закрытые приглашения не сохраняются; Backspace — сброс",
                    )),
                ],
                buttons: vec![],
                focused_button: 0,
                max_width: 90,
                max_height: area.height,
                hint_entries: vec![
                    HintEntry {
                        key: "Tab",
                        label: lang.tr("Direction", "Направление"),
                        priority: 0,
                        is_help: false,
                    },
                    HintEntry {
                        key: "Esc",
                        label: lang.tr("Close", "Закрыть"),
                        priority: 1,
                        is_help: false,
                    },
                ],
            },
            theme,
            buf,
        );
    }
}

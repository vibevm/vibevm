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
        let rows = vec![
            String::new(),
            format!(
                "{}: {}",
                lang.tr("Input (masked)", "Ввод (скрыт)"),
                self.input.masked()
            ),
            status.into(),
            format!(
                "{}: {}",
                lang.tr("Output", "Результат"),
                self.output.as_deref().unwrap_or("")
            ),
            lang.tr(
                "Private invites are not retained; Backspace resets",
                "Закрытые приглашения не сохраняются; Backspace — сброс",
            )
            .into(),
        ];
        let inner = super::modals::draw_lines(
            lang.tr("Social-link workshop", "Мастерская социальных ссылок"),
            &rows,
            1,
            area,
            buf,
            theme,
            lang,
        );
        let mut direction = SegmentedSwitch::new(vec![
            lang.tr("t.me → Social text", "t.me → Социальный текст")
                .into(),
            lang.tr("Social text → t.me", "Социальный текст → t.me")
                .into(),
        ])
        .focused(true);
        direction.set_active(self.direction.active());
        direction.render(
            Rect::new(inner.x, inner.y, inner.width, inner.height.min(1)),
            buf,
            theme,
        );
    }
}

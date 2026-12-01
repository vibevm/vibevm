//! Terminal-only login input; embedded command adapters must opt out.
use crate::commands::tg_i18n::tr;
use crate::output;
use std::io::{self, BufRead, IsTerminal, Write};
use vibe_registry::spot::accounts::{LoginPrompt, SpotAccountError};

pub(crate) struct StdinLoginPrompt {
    reader: io::BufReader<io::Stdin>,
    attended: bool,
}

impl StdinLoginPrompt {
    pub(crate) fn new() -> Self {
        Self {
            reader: io::BufReader::new(io::stdin()),
            attended: true,
        }
    }

    pub(crate) fn for_context(ctx: &output::Context) -> Self {
        Self {
            attended: !ctx.is_json() && !ctx.is_unattended(),
            ..Self::new()
        }
    }

    pub(crate) fn read_secret(&mut self, label: &str) -> Result<Option<String>, SpotAccountError> {
        if !self.attended {
            return Err(SpotAccountError::Cancelled);
        }
        crate::commands::tg_progress::input(|| {
            if !io::stdin().is_terminal() {
                return self.read_line_prompt(label);
            }
            eprint!("{label}: ");
            io::stderr()
                .flush()
                .map_err(|_| SpotAccountError::Cancelled)?;
            let value = console::Term::stderr()
                .read_secure_line()
                .map_err(|_| SpotAccountError::Cancelled)?;
            eprintln!();
            Ok((!value.is_empty()).then_some(value))
        })
    }
    fn read_line_prompt(&mut self, label: &str) -> Result<Option<String>, SpotAccountError> {
        if !self.attended {
            return Err(SpotAccountError::Cancelled);
        }
        eprint!("{label}: ");
        let _ = io::stderr().flush();
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
        if trimmed.is_empty() {
            return Ok(None);
        }
        Ok(Some(trimmed))
    }
}

impl LoginPrompt for StdinLoginPrompt {
    fn code_delivery(&mut self, hint: &str) {
        if !self.attended {
            return;
        }
        eprintln!(
            "{} {}.",
            tr("Login code sent via", "Канал доставки кода:"),
            match hint {
                "Telegram app" => tr(hint, "приложение Telegram"),
                "email setup required in official Telegram client" =>
                    tr(hint, "настройте почту в официальном клиенте Telegram"),
                _ => hint,
            }
        );
    }
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        self.read_secret(tr("Telegram phone number", "Номер телефона Telegram"))
    }

    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        self.read_secret(tr("Telegram login code", "Код входа в Telegram"))
    }

    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        if !self.attended {
            return Err(SpotAccountError::Cancelled);
        }
        let label = tr(
            "Telegram 2FA password",
            "Пароль двухэтапной аутентификации Telegram",
        );
        if super::super::tg_prompts::interactive() {
            return super::super::tg_progress::input(|| {
                eprint!("{label}: ");
                let mut out = io::stderr();
                out.flush().map_err(|_| SpotAccountError::Cancelled)?;
                super::super::tg_auth::masked_keys(&mut out)
                    .map_err(|_| SpotAccountError::Cancelled)
            });
        }
        self.read_line_prompt(label)
    }
}

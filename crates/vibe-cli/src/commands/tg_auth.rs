//! Attendance is captured by the CLI, then injected into a particular source operation.
use super::{tg::StdinLoginPrompt, tg_qr::TerminalQrLoginPrompt};
use crate::{
    commands::tg_i18n::{keyring_hint, tr},
    output,
};
use std::{
    cell::Cell,
    io::{self, IsTerminal, Write},
    path::Path,
    sync::{Arc, Mutex},
};
use vibe_registry::spot::{
    accounts::{
        AccountManager, PinnedAccount, SpotAccountError, SpotLoginHook, format_login_instructions,
    },
    transport::TelegramTransport,
};
thread_local! {static ATTENDED:Cell<bool>=const{Cell::new(false)};}
pub(crate) struct Attendance(bool);
impl Drop for Attendance {
    fn drop(&mut self) {
        ATTENDED.set(self.0);
    }
}
pub(crate) fn scope(ctx: &output::Context, offline: bool) -> Attendance {
    Attendance(
        ATTENDED.replace(
            !offline && !ctx.is_json() && !ctx.is_unattended() && io::stdin().is_terminal(),
        ),
    )
}
static PROMPT: Mutex<()> = Mutex::new(());
struct Hook;
impl SpotLoginHook for Hook {
    fn ensure_logged_in(
        &self,
        settings: &Path,
        alias: Option<&str>,
        t: &dyn TelegramTransport,
    ) -> Result<(), SpotAccountError> {
        ensure(settings, alias, t, true)
    }
}
pub(crate) fn bind(
    op: vibe_package_source::SourceOperation,
    offline: bool,
) -> vibe_package_source::SourceOperation {
    if !offline && ATTENDED.get() {
        op.with_spot_login_hook(Arc::new(Hook))
    } else {
        op
    }
}
pub(crate) fn ensure_for_command(
    settings: &Path,
    alias: Option<&str>,
    t: &dyn TelegramTransport,
) -> Result<(), SpotAccountError> {
    ensure(settings, alias, t, ATTENDED.get())
}
fn ensure(
    settings: &Path,
    alias: Option<&str>,
    t: &dyn TelegramTransport,
    attended: bool,
) -> Result<(), SpotAccountError> {
    let _guard = PROMPT.lock().map_err(|_| SpotAccountError::Cancelled)?;
    let manager = crate::commands::tg::account_manager(settings);
    match manager.resolve_account_for_op(alias) {
        Ok(p) => {
            t.bind_account_session(&p.session, &p.account_id)?;
            return Ok(());
        }
        Err(SpotAccountError::LoginRequired { .. } | SpotAccountError::AccountNotFound { .. }) => {}
        Err(e) => return Err(e),
    }
    if !attended {
        return Err(SpotAccountError::LoginRequired {
            hint: format_login_instructions(alias),
        });
    }
    eprintln!(
        "{}",
        tr(
            "Telegram login is required for this operation.",
            "Для этой операции нужен вход в Telegram."
        )
    );
    let manager =
        choose_storage(manager, false, false, true).map_err(|_| SpotAccountError::Cancelled)?;
    let p = login(&manager, alias.filter(|a| *a != "default"), t, None)?;
    t.bind_account_session(&p.session, &p.account_id)?;
    Ok(())
}
pub(super) fn login(
    manager: &AccountManager,
    alias: Option<&str>,
    t: &dyn TelegramTransport,
    qr: Option<bool>,
) -> Result<PinnedAccount, SpotAccountError> {
    let qr = crate::commands::tg_progress::input(|| {
        Ok(match qr {
            Some(q) => q,
            None if super::tg_prompts::interactive() => {
                super::tg_prompts::choose(
                    tr("Telegram login method", "Способ входа в Telegram"),
                    &[
                        tr("QR code (recommended)", "QR-код (рекомендуется)"),
                        tr("Phone number", "Номер телефона"),
                    ],
                    0,
                )
                .ok_or(SpotAccountError::Cancelled)?
                    == 0
            }
            None if io::stdin().is_terminal() => {
                eprint!(
                    "{}",
                    tr(
                        "Telegram login method: [1] QR code (recommended), [2] Phone number [1]: ",
                        "Способ входа в Telegram: [1] QR-код (рекомендуется), [2] номер телефона [1]: "
                    )
                );
                io::stderr()
                    .flush()
                    .map_err(|_| SpotAccountError::Cancelled)?;
                let mut line = String::new();
                if io::stdin()
                    .read_line(&mut line)
                    .map_err(|_| SpotAccountError::Cancelled)?
                    == 0
                {
                    return Err(SpotAccountError::Cancelled);
                }
                match line.trim() {
                    "" | "1" => true,
                    "2" => false,
                    _ => return Err(SpotAccountError::Cancelled),
                }
            }
            None => false,
        })
    })?;
    if qr {
        manager.login_qr_interactive(alias, &mut TerminalQrLoginPrompt::new()?, t)
    } else {
        manager.login_interactive(alias, &mut StdinLoginPrompt::new(), t)
    }
}

use anyhow::{Result as CliResult, bail};
/// Interactive only: mask each character and erase a mask on Backspace. Never read a redirected terminal.
pub(super) fn masked_keys(out: &mut impl Write) -> io::Result<Option<String>> {
    let term = console::Term::stderr();
    if !term.is_term() {
        return Ok(None);
    }
    masked_input(out, || term.read_key_raw())
}
fn masked_input(
    out: &mut impl Write,
    mut read: impl FnMut() -> io::Result<console::Key>,
) -> io::Result<Option<String>> {
    use console::Key;
    let mut value = String::new();
    loop {
        match read() {
            Ok(Key::Enter) => {
                writeln!(out)?;
                return Ok((!value.is_empty()).then_some(value));
            }
            Ok(Key::CtrlC | Key::Escape | Key::Char('\x03' | '\x04')) | Err(_) => {
                writeln!(out)?;
                return Ok(None);
            }
            Ok(Key::Backspace) => {
                if value.pop().is_some() {
                    write!(out, "\x08 \x08")?;
                }
            }
            Ok(Key::Char(c)) if !c.is_control() => {
                value.push(c);
                write!(out, "*")?;
            }
            _ => {}
        }
        out.flush()?;
    }
}
fn masked(prompt: &mut StdinLoginPrompt, label: &str) -> CliResult<Option<String>> {
    if !io::stdin().is_terminal() {
        return Ok(prompt.read_secret(label)?);
    }
    eprint!("{label}: ");
    io::stderr().flush()?;
    Ok(masked_keys(&mut io::stderr())?)
}
pub(super) fn set_pin(manager: &AccountManager, account: &str, optional: bool) -> CliResult<bool> {
    let mut prompt = StdinLoginPrompt::new();
    loop {
        let label = if optional {
            tr(
                "Optional: set write-protection PIN (Enter or Esc to skip)",
                "Необязательно: задайте PIN для записи (Enter или Esc — пропустить)",
            )
        } else {
            tr(
                "New write-protection PIN (Enter or Esc to cancel)",
                "Новый PIN для записи (Enter или Esc — отмена)",
            )
        };
        let Some(pin) = masked(&mut prompt, label)? else {
            return Ok(false);
        };
        if pin.chars().count() < 4 {
            if optional {
                eprintln!(
                    "{}",
                    tr(
                        "PIN must contain at least four characters. Try again, or press Enter/Esc to skip.",
                        "PIN должен содержать не менее четырёх символов. Повторите ввод или нажмите Enter/Esc, чтобы пропустить."
                    )
                );
                continue;
            }
            bail!(
                "{}",
                tr(
                    "PIN must contain at least four characters",
                    "PIN должен содержать не менее четырёх символов"
                )
            )
        }
        let Some(confirm) = masked(
            &mut prompt,
            tr(
                "Confirm write-protection PIN (Enter or Esc to skip)",
                "Повторите PIN для записи (Enter или Esc — пропустить)",
            ),
        )?
        else {
            return Ok(false);
        };
        if confirm != pin {
            if optional {
                eprintln!(
                    "{}",
                    tr(
                        "PINs did not match. Try again, or press Enter/Esc to skip.",
                        "PIN не совпадают. Повторите ввод или нажмите Enter/Esc, чтобы пропустить."
                    )
                );
                continue;
            }
            bail!("{}", tr("PINs did not match", "PIN не совпадают"))
        }
        manager.set_write_pin(account, &pin)?;
        return Ok(true);
    }
}
pub(super) fn offer_optional_pin(manager: &AccountManager, account: &str) {
    crate::commands::tg_progress::input(|| {
        match if super::tg_prompts::interactive()
            && !super::tg_prompts::confirm(tr(
                "Set a write-protection PIN?",
                "Задать PIN для записи?",
            )) {
            Ok(false)
        } else {
            set_pin(manager, account, true)
        } {
            Ok(true) => eprintln!(
                "{}",
                tr(
                    "Write-protection PIN enabled.",
                    "Защита записи с помощью PIN включена."
                )
            ),
            Ok(false) => eprintln!(
                "{}",
                tr(
                    "Skipped write-protection PIN (you can set one later with `vibe tg protect`).",
                    "PIN для записи не задан. Позже его можно задать командой `vibe tg protect`."
                )
            ),
            Err(_) => {
                eprintln!(
                    "{}",
                    tr(
                        "Account linked; PIN setup was unsuccessful. Use `vibe tg protect` to retry.",
                        "Учётная запись подключена; задать PIN не удалось. Повторите с помощью `vibe tg protect`."
                    )
                )
            }
        }
    })
}
pub(super) fn protect(
    ctx: &output::Context,
    manager: &AccountManager,
    account: &str,
    clear: bool,
) -> CliResult<()> {
    if ctx.is_captured() {
        bail!("PIN changes require a separate interactive terminal invocation");
    }
    crate::commands::tg_progress::input(|| {
        let p = manager.resolve_account_for_op(Some(account))?;
        let was_enabled = manager.has_write_pin(&p.account_id)?;
        let mut cancelled = false;
        if was_enabled {
            match masked(
                &mut StdinLoginPrompt::new(),
                tr("Current write-protection PIN", "Текущий PIN для записи"),
            )? {
                None => cancelled = true,
                Some(pin) if !manager.verify_write_pin(&p.account_id, &pin)? => {
                    bail!(
                        "{}",
                        tr("Incorrect write-protection PIN", "Неверный PIN для записи")
                    )
                }
                _ => {}
            }
        }
        if !cancelled {
            if clear {
                manager.clear_write_pin(&p.account_id)?
            } else {
                cancelled = !set_pin(manager, &p.account_id, false)?
            }
        }
        let enabled = if cancelled { was_enabled } else { !clear };
        if ctx.is_json() {
            ctx.emit_json(&serde_json::json!({"write_pin_enabled":enabled,"cancelled":cancelled}))
        } else {
            super::tg_ui::done(
                ctx,
                if cancelled {
                    tr("PIN change cancelled.", "Изменение PIN отменено.")
                } else {
                    tr("Write protection changed", "Защита записи изменена")
                },
                &[
                    (tr("Account", "Учётная запись"), p.identity()),
                    (
                        tr("Write PIN enabled", "PIN для записи"),
                        if enabled {
                            tr("yes", "да")
                        } else {
                            tr("no", "нет")
                        }
                        .into(),
                    ),
                ],
            );
            Ok(())
        }
    })
}

const FILE_WARNING: &str = "File-only setup is simpler, but your Telegram session and private peer cache are stored unencrypted. Malware that reads them could steal your account session.";
fn file_warning() -> &'static str {
    tr(
        FILE_WARNING,
        "Файл без шифрования проще, но сеанс Telegram и кэш сохраняются открытым текстом. Вредоносная программа сможет прочитать их и похитить сеанс.",
    )
}
fn confirm_file_fallback() -> bool {
    eprintln!(
        "{} {}",
        tr(
            "The OS keyring is unavailable.",
            "Системное хранилище ключей недоступно."
        ),
        file_warning()
    );
    if super::tg_prompts::interactive() {
        return super::tg_prompts::confirm(tr(
            "Use unencrypted storage instead?",
            "Использовать файл без шифрования?",
        ));
    }
    eprint!(
        "{}",
        tr(
            "Use unencrypted storage instead? [y/N]: ",
            "Использовать файл без шифрования? [д/Н]: "
        )
    );
    let _ = io::stderr().flush();
    let mut line = String::new();
    io::stdin().read_line(&mut line).is_ok()
        && matches!(line.trim(), "y" | "Y" | "yes" | "д" | "Д" | "да")
}
pub(super) fn choose_storage(
    manager: AccountManager,
    plain: bool,
    keyring: bool,
    interactive: bool,
) -> CliResult<AccountManager> {
    crate::commands::tg_progress::input(|| {
        if plain {
            return Ok(manager.with_file_only());
        }
        if keyring || !interactive || !io::stdin().is_terminal() {
            manager.probe_keyring().map_err(|_| {
                anyhow::anyhow!(
                    "{} {}",
                    tr(
                        "OS keyring unavailable.",
                        "Системное хранилище ключей недоступно."
                    ),
                    keyring_hint()
                )
            })?;
            return Ok(manager);
        }
        eprintln!("{}", file_warning());
        let selection = if super::tg_prompts::interactive() {
            super::tg_prompts::choose(
                tr("Storage choice", "Выбор хранилища"),
                &[
                    tr(
                        "OS Keyring (encrypted session & cache, recommended)",
                        "Системное хранилище (шифрование сеанса и кэша, рекомендуется)",
                    ),
                    tr(
                        "Plain file (unencrypted, lower security)",
                        "Файл без шифрования (проще, но ниже безопасность)",
                    ),
                ],
                0,
            )
        } else {
            eprint!(
                "{}",
                tr(
                    "[1] OS Keyring / [2] Plain file [1]: ",
                    "[1] Системное хранилище / [2] Файл [1]: "
                )
            );
            io::stderr().flush()?;
            let mut line = String::new();
            match io::stdin().read_line(&mut line)? {
                0 => None,
                _ => match line.trim() {
                    "" | "1" => Some(0),
                    "2" => Some(1),
                    _ => None,
                },
            }
        };
        match selection {
            Some(0) => {
                if manager.probe_keyring().is_ok() {
                    Ok(manager.with_file_fallback_consent(confirm_file_fallback))
                } else {
                    eprintln!("{}", keyring_hint());
                    if confirm_file_fallback() {
                        Ok(manager.with_file_only())
                    } else {
                        bail!("{}", tr("login cancelled", "Вход отменён"))
                    }
                }
            }
            Some(1) => Ok(manager.with_file_only()),
            _ => bail!("{}", tr("login cancelled", "Вход отменён")),
        }
    })
}

#[cfg(test)]
mod mask_tests {
    use super::*;
    use console::Key;
    #[test]
    fn masked_unicode_backspace_and_cancel() {
        let mut out = vec![];
        let mut keys = [Key::Char('Ж'), Key::Char('火'), Key::Backspace, Key::Enter].into_iter();
        assert_eq!(
            masked_input(&mut out, || keys
                .next()
                .ok_or_else(|| io::Error::other("EOF")))
            .unwrap()
            .as_deref(),
            Some("Ж")
        );
        assert_eq!(out, b"**\x08 \x08\n");
        assert!(
            masked_input(&mut vec![], || Ok(Key::Escape))
                .unwrap()
                .is_none()
        )
    }
}

//! Attendance is captured by the CLI, then injected into a particular source operation.
use super::{tg::StdinLoginPrompt, tg_qr::TerminalQrLoginPrompt};
use crate::output;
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
    eprintln!("Telegram login is required for this operation.");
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
    let qr = match qr {
        Some(q) => q,
        None if io::stdin().is_terminal() => {
            eprint!("Telegram login method: [1] QR code (recommended), [2] Phone number [1]: ");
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
    };
    if qr {
        manager.login_qr_interactive(alias, &mut TerminalQrLoginPrompt::new()?, t)
    } else {
        manager.login_interactive(alias, &mut StdinLoginPrompt::new(), t)
    }
}

use anyhow::{Result as CliResult, bail};
pub(super) fn set_pin(manager: &AccountManager, account: &str, optional: bool) -> CliResult<()> {
    let mut prompt = StdinLoginPrompt::new();
    let first = prompt.read_secret(if optional {
        "Optional: set write-protection PIN (Enter to skip)"
    } else {
        "New write-protection PIN"
    })?;
    let Some(pin) = first else {
        if optional {
            return Ok(());
        }
        bail!("PIN required")
    };
    if prompt.read_secret("Confirm PIN")?.as_deref() != Some(&pin) {
        bail!("PINs do not match");
    }
    manager.set_write_pin(account, &pin)?;
    Ok(())
}
pub(super) fn protect(
    ctx: &output::Context,
    manager: &AccountManager,
    account: &str,
    clear: bool,
) -> CliResult<()> {
    let p = manager.resolve_account_for_op(Some(account))?;
    if manager
        .list_accounts()?
        .iter()
        .any(|a| a.account_id == p.account_id && a.write_pin_enabled)
    {
        let pin = StdinLoginPrompt::new()
            .read_secret("Current write-protection PIN")?
            .ok_or_else(|| anyhow::anyhow!("PIN required"))?;
        if !manager.verify_write_pin(&p.account_id, &pin)? {
            bail!("Incorrect write-protection PIN");
        }
    }
    if clear {
        manager.clear_write_pin(account)?;
    } else {
        set_pin(manager, account, false)?;
    }
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"write_pin_enabled":!clear}))
    } else {
        println!("Write PIN enabled: {}", !clear);
        Ok(())
    }
}

const FILE_WARNING: &str = "File-only setup is simpler, but your Telegram session and private peer cache are stored unencrypted. Malware that reads them could steal your account session.";
fn confirm_file_fallback() -> bool {
    eprintln!("The OS keyring is unavailable. {FILE_WARNING}");
    eprint!("Use unencrypted storage instead? [y/N]: ");
    let _ = io::stderr().flush();
    let mut line = String::new();
    io::stdin().read_line(&mut line).is_ok() && matches!(line.trim(), "y" | "Y" | "yes")
}
pub(super) fn choose_storage(
    manager: AccountManager,
    plain: bool,
    keyring: bool,
    interactive: bool,
) -> CliResult<AccountManager> {
    if plain {
        return Ok(manager.with_file_only());
    }
    if keyring || !interactive || !io::stdin().is_terminal() {
        return Ok(manager);
    }
    eprintln!(
        "[1] OS Keyring + encrypted session/cache (recommended)\n[2] Plain file, no OS keyring\n{FILE_WARNING}"
    );
    eprint!("Storage choice [1]: ");
    io::stderr().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        bail!("login cancelled");
    }
    match line.trim() {
        "1" | "" => Ok(manager.with_file_fallback_consent(confirm_file_fallback)),
        "2" => Ok(manager.with_file_only()),
        _ => bail!("login cancelled"),
    }
}

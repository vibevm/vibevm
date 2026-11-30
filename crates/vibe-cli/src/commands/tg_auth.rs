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
    let manager = AccountManager::from_settings_dir(settings);
    match manager.resolve_account_for_op(alias) {
        Ok(_) => return Ok(()),
        Err(SpotAccountError::LoginRequired { .. } | SpotAccountError::AccountNotFound { .. }) => {}
        Err(e) => return Err(e),
    }
    if !attended {
        return Err(SpotAccountError::LoginRequired {
            hint: format_login_instructions(alias),
        });
    }
    eprintln!("Telegram login is required for this operation.");
    login(&manager, alias.filter(|a| *a != "default"), t, None).map(|_| ())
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

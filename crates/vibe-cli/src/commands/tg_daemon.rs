//! Resident Telegram service composition (PROP-088#TG-ACCOUNT).
use super::{
    tg::mock_state_path,
    tg_daemon_confirm::{Presentation, Terminal},
    tg_daemon_proc as proc,
};
use crate::commands::{tg_i18n::tr, tg_ui as ui};
use crate::{
    cli::{DaemonMode, TgDaemonCommand as Cmd},
    output,
};
use anyhow::{Result, bail};
use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    path::Path,
    rc::Rc,
    sync::Arc,
};
use vibe_registry::spot::{accounts::FileMockOsKeyring, daemon::*, transport::*};
thread_local! {static OPTIONS:Cell<(bool,bool)>=const{Cell::new((false,false))};}
thread_local! {
    static CONFIRM_HANDLER: RefCell<Option<Arc<dyn TtyConfirmHandler>>> = const { RefCell::new(None) };
}
/// Restores this thread's previous handler; cannot cross a thread boundary.
pub(crate) struct ConfirmGuard {
    previous: Option<Arc<dyn TtyConfirmHandler>>,
    _thread: PhantomData<Rc<()>>,
}
impl Drop for ConfirmGuard {
    fn drop(&mut self) {
        CONFIRM_HANDLER.with(|slot| *slot.borrow_mut() = self.previous.take());
    }
}
pub(crate) fn with_confirm_handler(handler: Arc<dyn TtyConfirmHandler>) -> ConfirmGuard {
    ConfirmGuard {
        previous: CONFIRM_HANDLER.with(|slot| slot.replace(Some(handler))),
        _thread: PhantomData,
    }
}
pub(crate) fn has_confirm_handler() -> bool {
    CONFIRM_HANDLER.with(|slot| slot.borrow().is_some())
}
/// Nonempty SSH indicators select in-band approval on every host OS.
/// Values are only inspected as booleans and never retained or displayed.
pub(crate) fn is_remote_ssh() -> bool {
    remote_ssh_with(|name| crate::read_env_opt(name).is_some())
}
fn remote_ssh_with(present: impl Fn(&str) -> bool) -> bool {
    ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
        .into_iter()
        .any(present)
}
fn confirm_handler() -> Arc<dyn TtyConfirmHandler> {
    CONFIRM_HANDLER
        .with(|slot| slot.borrow().clone())
        .unwrap_or_else(|| Arc::new(Terminal))
}
/// A captured host is attended only through its explicit confirmation bridge.
pub(super) fn attended(ctx: &output::Context) -> bool {
    has_confirm_handler() || (!ctx.is_unattended() && !ctx.is_json())
}
pub(super) struct Options((bool, bool), PhantomData<Rc<()>>);
impl Drop for Options {
    fn drop(&mut self) {
        OPTIONS.set(self.0)
    }
}
pub(super) fn options(direct: bool, attended: bool) -> Options {
    Options(OPTIONS.replace((direct, attended)), PhantomData)
}
pub(super) fn live(settings: &Path) -> Result<DaemonTelegramTransport> {
    let c = DaemonTelegramTransport::connect(settings)?;
    c.status()?;
    Ok(c)
}
pub(super) fn open(settings: &Path) -> Result<Arc<dyn TelegramTransport>> {
    let (direct, attended) = OPTIONS.get();
    let mock = mock_state_path();
    let mut c = if let Some(path) = &mock {
        if direct || !settings.join("tg/private/daemon.json").exists() {
            vibe_registry::spot::progress::emit(vibe_registry::spot::progress::Phase::Direct);
            return Ok(Arc::new(
                FileMockTelegramTransport::new(path).with_direct_progress(),
            ));
        }
        vibe_registry::spot::progress::emit(vibe_registry::spot::progress::Phase::Daemon);
        live(settings)?.with_keyring(Arc::new(FileMockOsKeyring::beside_mock_state(path)))
    } else if direct {
        vibe_registry::spot::progress::emit(vibe_registry::spot::progress::Phase::Direct);
        return Ok(Arc::new(DaemonTelegramTransport::direct_read_only(
            Arc::new(
                GrammersTransport::new(GrammersApiConfig::load(settings)?)?
                    .with_persistent_cache(settings),
            ),
        )));
    } else {
        vibe_registry::spot::progress::emit(vibe_registry::spot::progress::Phase::Daemon);
        proc::start(settings, DaemonMode::Auto)?
    };
    c = c.with_inband_confirmation(is_remote_ssh() || has_confirm_handler());
    if attended {
        c = c.with_handler(confirm_handler())
    }
    Ok(Arc::new(c))
}
pub(super) fn run(ctx: &output::Context, settings: &Path, cmd: Cmd, offline: bool) -> Result<()> {
    if offline {
        bail!(
            "{}",
            tr(
                "Telegram daemon control is unavailable offline",
                "Управление демоном Telegram недоступно в автономном режиме"
            )
        )
    }
    let value = match cmd {
        Cmd::Serve {
            settings_dir,
            confirm_mode,
        } => {
            let mock = mock_state_path();
            let mode = match confirm_mode {
                DaemonMode::Auto => ConfirmMode::Auto,
                DaemonMode::Gui => ConfirmMode::Gui,
                DaemonMode::Tty => ConfirmMode::Tty,
                DaemonMode::DenyAll => ConfirmMode::DenyAll,
            };
            let gate = Arc::new(Presentation {
                mode: confirm_mode,
                mock: mock.is_some(),
            });
            if let Some(path) = mock {
                DaemonServer::bind(
                    &settings_dir,
                    Arc::new(FileMockTelegramTransport::new(path)),
                    mode,
                    gate,
                )?
                .serve()?
            } else {
                let t = Arc::new(
                    GrammersTransport::new(GrammersApiConfig::load(&settings_dir)?)?
                        .with_persistent_cache(&settings_dir),
                );
                DaemonServer::bind(&settings_dir, t.clone(), mode, gate)?
                    .with_session_count(move || t.active_session_count())
                    .serve()?
            }
            return Ok(());
        }
        Cmd::Start { confirm_mode } => {
            proc::start(settings, confirm_mode)?;
            status(settings)?
        }
        Cmd::Status => {
            proc::prune(settings)?;
            status(settings)?
        }
        Cmd::Stop { force } => {
            proc::stop(settings, force)?;
            status(settings)?
        }
        Cmd::Kill => {
            proc::stop(settings, true)?;
            status(settings)?
        }
        Cmd::StopAll { force } => {
            proc::all(settings, force)?;
            status(settings)?
        }
    };
    if ctx.is_json() {
        ctx.emit_json(&value)?
    } else {
        ui::daemon(ctx, &value);
    }
    Ok(())
}
#[cfg(test)]
#[path = "tg_daemon_tests.rs"]
mod tests;

fn status(settings: &Path) -> Result<serde_json::Value> {
    if !settings.join("tg/private/daemon.json").exists() {
        return Ok(serde_json::json!({"running":false}));
    }
    let mut v = serde_json::to_value(live(settings)?.status()?)?;
    v["running"] = true.into();
    v["confirmation_note"]="TTY without a PIN guards against unattended writes, not hostile same-user clients. GUI approval is independent of the client; configured PINs are verified by the daemon.".into();
    Ok(v)
}

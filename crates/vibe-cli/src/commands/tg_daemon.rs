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
use std::{cell::Cell, path::Path, sync::Arc};
use vibe_registry::spot::{accounts::FileMockOsKeyring, daemon::*, transport::*};
thread_local! {static OPTIONS:Cell<(bool,bool)>=const{Cell::new((false,false))};}
pub(super) struct Options((bool, bool));
impl Drop for Options {
    fn drop(&mut self) {
        OPTIONS.set(self.0)
    }
}
pub(super) fn options(direct: bool, attended: bool) -> Options {
    Options(OPTIONS.replace((direct, attended)))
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
    if attended {
        c = c.with_handler(Arc::new(Terminal))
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
fn status(settings: &Path) -> Result<serde_json::Value> {
    if !settings.join("tg/private/daemon.json").exists() {
        return Ok(serde_json::json!({"running":false}));
    }
    let mut v = serde_json::to_value(live(settings)?.status()?)?;
    v["running"] = true.into();
    v["confirmation_note"]="TTY without a PIN guards against unattended writes, not hostile same-user clients. GUI approval is independent of the client; configured PINs are verified by the daemon.".into();
    Ok(v)
}

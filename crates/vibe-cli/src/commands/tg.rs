//! `vibe tg` account manager command (`PROP-088#TG-ACCOUNT`, `#TG-DEFAULT`, `#TG-CACHE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT");

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, bail};
use serde::Serialize;
use vibe_core::{GlobalRegistryConfig, manifest::RegistrySection};
use vibe_registry::spot::accounts::{
    AccountManager, LiveSessionState, LoginPrompt, LogoutReport, PLAINTEXT_CACHE_NOTICE,
    RenameReport, SpotAccountError,
};
use vibe_registry::spot::transport::{PeerId, TelegramError, TelegramTransport};

use crate::cli::{TgArgs, TgCacheSubcommand, TgSubcommand};
use crate::commands::secrets::admitted_settings;
use crate::commands::tg_spot::run_spot_repo_cmd;
use crate::output;

/// Environment variable pointing to a stateful cross-process mock Telegram state file.
pub const SPOT_MOCK_STATE_ENV: &str = "VIBE_SPOT_MOCK_STATE";

#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "ambient-env: `VIBE_SPOT_MOCK_STATE` selects the Stage 1 cross-process mock Telegram state file at the `vibe tg` CLI command composition boundary (PROP-088#TG-MOCK-FIRST)"
)]
pub(super) fn mock_state_path() -> Option<std::path::PathBuf> {
    std::env::var_os(SPOT_MOCK_STATE_ENV)
        .filter(|p| !p.is_empty())
        .map(Into::into)
}
pub(crate) fn account_manager(settings: &Path) -> AccountManager {
    let manager = AccountManager::from_settings_dir(settings);
    if let Some(path) = mock_state_path() {
        manager.with_keyring(Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&path),
        ))
    } else {
        manager
    }
}
pub(crate) fn open_spot_transport(
    settings: &Path,
    offline: bool,
) -> Result<Arc<dyn TelegramTransport>> {
    if offline {
        return Err(anyhow::anyhow!("{}", TelegramError::Offline));
    }
    super::tg_daemon::open(settings)
}

pub fn run(ctx: &output::Context, args: TgArgs, offline: bool) -> Result<()> {
    if args.command.is_none()
        && console::user_attended()
        && io::stdin().is_terminal()
        && !ctx.is_json()
        && !ctx.is_quiet()
        && !ctx.is_unattended()
    {
        return super::workspace_tui::run(super::workspace_tui::Screen::Telegram, None, offline);
    }
    if let Some(TgSubcommand::SocialLink { url }) = &args.command {
        return ui::social_link(ctx, url);
    }
    let settings = admitted_settings()?;
    let _options =
        super::tg_daemon::options(args.no_daemon, !ctx.is_unattended() && !ctx.is_json());
    let manager = account_manager(&settings);
    let registries = load_global_registries(&settings);

    match args.command.unwrap_or(TgSubcommand::List) {
        TgSubcommand::Daemon(args) => super::tg_daemon::run(ctx, &settings, args.command, offline),
        TgSubcommand::List => run_list(ctx, &manager),
        TgSubcommand::Status { account, check } => {
            run_status(ctx, &settings, &manager, account.as_deref(), check, offline)
        }
        TgSubcommand::SocialLink { url } => ui::social_link(ctx, &url),
        TgSubcommand::Login { .. } if offline => bail!("{}", TelegramError::Offline),
        TgSubcommand::Login { .. } if ctx.is_unattended() => {
            bail!(
                "{}",
                tr(
                    "cannot run interactive `vibe tg login` in unattended mode",
                    "Для `vibe tg login` нужен интерактивный режим"
                )
            )
        }
        TgSubcommand::Login {
            name,
            qr,
            phone,
            allow_file_session,
            keyring,
        } => run_login(
            ctx,
            &settings,
            &choose_storage(
                manager,
                allow_file_session,
                keyring,
                !ctx.is_unattended() && !ctx.is_json() && !offline,
            )?,
            name.as_deref(),
            offline,
            if qr {
                Some(true)
            } else if phone {
                Some(false)
            } else {
                None
            },
        ),
        TgSubcommand::Protect { account, clear } => protect(
            ctx,
            &manager,
            account.as_deref().unwrap_or("default"),
            clear,
        ),
        TgSubcommand::Rename { old, new } => run_rename(ctx, &manager, &old, &new, &registries),
        TgSubcommand::Default { name } => run_default(ctx, &manager, &name),
        TgSubcommand::Logout {
            name,
            new_default,
            yes,
        } => run_logout(
            ctx,
            &settings,
            &manager,
            &name,
            new_default.as_deref(),
            yes,
            &registries,
            offline,
        ),
        TgSubcommand::Remove {
            name,
            new_default,
            yes,
        } => run_remove(
            ctx,
            &manager,
            &name,
            new_default.as_deref(),
            yes,
            &registries,
        ),
        TgSubcommand::Cache(cache) => match cache.command {
            TgCacheSubcommand::Clear { account, peer } => {
                run_cache_clear(ctx, &manager, account.as_deref(), peer.as_deref())
            }
        },
        TgSubcommand::Spot(spot) => run_spot_repo_cmd(ctx, &settings, spot.command, offline),
    }
}

fn load_global_registries(settings: &Path) -> Vec<RegistrySection> {
    let path = settings.join("registry.toml");
    if !path.is_file() {
        return Vec::new();
    }
    GlobalRegistryConfig::load_from(&path)
        .map(|cfg| cfg.registries)
        .unwrap_or_default()
}

fn run_list(ctx: &output::Context, manager: &AccountManager) -> Result<()> {
    let accounts = manager.list_accounts()?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct ListJson<'a> {
            accounts: &'a [vibe_registry::spot::accounts::AccountSummary],
            cache_notice: &'static str,
        }
        ctx.emit_json(&ListJson {
            accounts: &accounts,
            cache_notice: PLAINTEXT_CACHE_NOTICE,
        })?;
        return Ok(());
    }
    ui::accounts(ctx, &accounts);
    Ok(())
}

fn run_status(
    ctx: &output::Context,
    settings: &Path,
    manager: &AccountManager,
    account: Option<&str>,
    check: bool,
    offline: bool,
) -> Result<()> {
    let pinned = manager.resolve_account_for_op(account)?;
    let summary = manager
        .list_accounts()?
        .into_iter()
        .find(|p| p.account_id == pinned.account_id)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "{}",
                tr(
                    "account changed during status lookup",
                    "Учётная запись изменилась во время проверки состояния"
                )
            )
        })?;
    let live = if check {
        if offline {
            Some(LiveSessionState::Offline)
        } else {
            let transport = open_spot_transport(settings, false)?;
            let (_, state) = manager.check_live_status(account, false, transport.as_ref())?;
            Some(state)
        }
    } else {
        None
    };
    if ctx.is_json() {
        #[derive(Serialize)]
        struct StatusJson {
            protection: vibe_registry::spot::accounts::AccountProtection,
            write_pin_enabled: bool,
            account_id: String,
            alias: String,
            user_id: String,
            display_name: String,
            username: Option<String>,
            live_state: Option<LiveSessionState>,
        }
        ctx.emit_json(&StatusJson {
            protection: summary.protection,
            write_pin_enabled: summary.write_pin_enabled,
            account_id: pinned.account_id,
            alias: pinned.alias,
            user_id: pinned.user_id,
            display_name: pinned.display_name,
            username: pinned.username,
            live_state: live,
        })?;
        return Ok(());
    }
    ui::status(ctx, &summary, live.as_ref());
    Ok(())
}

fn run_login(
    ctx: &output::Context,
    settings: &Path,
    manager: &AccountManager,
    name: Option<&str>,
    offline: bool,
    qr: Option<bool>,
) -> Result<()> {
    if offline {
        bail!("{}", TelegramError::Offline);
    }
    if ctx.is_unattended() {
        bail!(
            "{}",
            tr(
                "cannot run interactive `vibe tg login` in unattended mode; run interactively so credentials stay local",
                "Для `vibe tg login` нужен интерактивный режим, чтобы учётные данные оставались на устройстве"
            )
        );
    }
    let transport = open_spot_transport(settings, false)?;
    let pinned = super::tg_auth::login(manager, name, transport.as_ref(), qr)?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct LoginJson {
            account_id: String,
            alias: String,
            user_id: String,
            display_name: String,
            username: Option<String>,
        }
        ctx.emit_json(&LoginJson {
            account_id: pinned.account_id,
            alias: pinned.alias,
            user_id: pinned.user_id,
            display_name: pinned.display_name,
            username: pinned.username,
        })?;
        return Ok(());
    }
    ui::done(
        ctx,
        tr(
            "Logged in Telegram account",
            "Подключена учётная запись Telegram",
        ),
        &[(tr("Account", "Учётная запись"), pinned.identity())],
    );
    if io::stdin().is_terminal() {
        match manager.list_accounts() {
            Ok(rows)
                if rows.iter().any(|a| {
                    a.account_id == pinned.account_id
                        && a.protection
                            == vibe_registry::spot::accounts::AccountProtection::OsKeyring
                }) =>
            {
                super::tg_auth::offer_optional_pin(manager, &pinned.account_id)
            }
            Err(_) => ctx.block_err(&crate::output::language::warning(tr(
                "Account linked; cannot offer PIN setup now.",
                "Учётная запись подключена; задать PIN сейчас нельзя.",
            ))),
            _ => {}
        }
    }
    Ok(())
}

fn run_rename(
    ctx: &output::Context,
    manager: &AccountManager,
    old: &str,
    new: &str,
    registries: &[RegistrySection],
) -> Result<()> {
    let report: RenameReport = manager.rename_account(old, new, registries)?;
    if ctx.is_json() {
        ctx.emit_json(&report)?;
        return Ok(());
    }
    let mut fields = vec![
        (
            tr("Previous alias", "Прежнее имя"),
            report.old_alias.clone(),
        ),
        (tr("Account", "Учётная запись"), report.identity()),
    ];
    if !report.affected_registries.is_empty() {
        fields.push((
            tr("References to update", "Обновите ссылки"),
            report.affected_registries.join(", "),
        ))
    }
    ui::done(
        ctx,
        tr("Telegram account renamed", "Учётная запись переименована"),
        &fields,
    );
    Ok(())
}

fn run_default(ctx: &output::Context, manager: &AccountManager, name: &str) -> Result<()> {
    let profile = manager.set_default(name)?;
    if ctx.is_json() {
        ctx.emit_json(&profile)?;
        return Ok(());
    }
    ui::done(
        ctx,
        tr(
            "Default Telegram account changed",
            "Учётная запись по умолчанию изменена",
        ),
        &[(tr("Account", "Учётная запись"), profile.identity())],
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_logout(
    ctx: &output::Context,
    settings: &Path,
    manager: &AccountManager,
    name: &str,
    new_default: Option<&str>,
    yes: bool,
    registries: &[RegistrySection],
    offline: bool,
) -> Result<()> {
    if offline {
        bail!("{}", SpotAccountError::CannotRevokeOffline);
    }
    ensure_confirmed(
        ctx,
        yes,
        &format!(
            "{} `{name}`?",
            tr(
                "Revoke Telegram session on server and remove local account",
                "Отозвать сеанс в Telegram и удалить локальную учётную запись"
            )
        ),
    )?;
    let transport = open_spot_transport(settings, false)?;
    let report = manager.logout_revoke(name, new_default, registries, false, transport.as_ref())?;
    emit_logout_report(ctx, &report)
}

fn run_remove(
    ctx: &output::Context,
    manager: &AccountManager,
    name: &str,
    new_default: Option<&str>,
    yes: bool,
    registries: &[RegistrySection],
) -> Result<()> {
    ensure_confirmed(
        ctx,
        yes,
        &format!(
            "{} `{name}`?",
            tr(
                "Remove local Telegram profile without revoking on server",
                "Удалить локальную запись, не отзывая сеанс в Telegram"
            )
        ),
    )?;
    let report = manager.forget_local(name, new_default, registries)?;
    emit_logout_report(ctx, &report)
}

fn emit_logout_report(ctx: &output::Context, report: &LogoutReport) -> Result<()> {
    if ctx.is_json() {
        ctx.emit_json(report)?;
        return Ok(());
    }
    ui::logout(ctx, report);
    Ok(())
}

fn run_cache_clear(
    ctx: &output::Context,
    manager: &AccountManager,
    account: Option<&str>,
    peer: Option<&str>,
) -> Result<()> {
    let reclaimed_bytes = match (account, peer) {
        (acc, Some(peer_id)) => {
            manager.clear_history_cache_for_peer(acc, &PeerId(peer_id.to_string()))?
        }
        (Some(acc), None) => manager.clear_history_cache_for_account(Some(acc))?,
        (None, None) => manager.clear_all_history_cache()?,
    };
    if ctx.is_json() {
        #[derive(Serialize)]
        struct ClearJson {
            reclaimed_bytes: u64,
            sessions_preserved: bool,
            keys_preserved: bool,
        }
        ctx.emit_json(&ClearJson {
            reclaimed_bytes,
            sessions_preserved: true,
            keys_preserved: true,
        })?;
        return Ok(());
    }
    ui::done(
        ctx,
        tr(
            "History cache cleared; sessions and keys preserved",
            "Кэш истории очищен; сеансы и ключи сохранены",
        ),
        &[(
            tr("Space reclaimed", "Освобождено"),
            crate::output::language::bytes(reclaimed_bytes),
        )],
    );
    Ok(())
}

pub(crate) fn ensure_confirmed(ctx: &output::Context, yes: bool, prompt: &str) -> Result<()> {
    crate::commands::tg_progress::input(|| {
        if yes {
            return Ok(());
        }
        if ctx.is_unattended() || !io::stdin().is_terminal() {
            bail!(
                "{}: {prompt}",
                tr(
                    "confirmation required; pass `--yes` to confirm",
                    "Требуется подтверждение; передайте --yes"
                )
            );
        }
        if super::tg_prompts::interactive() {
            if super::tg_prompts::confirm(prompt) {
                return Ok(());
            }
            bail!("{}", tr("operation cancelled", "Операция отменена"))
        }
        eprint!("{prompt} {}", tr("[y/N]: ", "[д/Н]: "));
        let _ = io::stderr().flush();
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "y" | "yes" | "д" | "да"
        ) {
            Ok(())
        } else {
            bail!("{}", tr("operation cancelled", "Операция отменена"))
        }
    })
}

pub(crate) struct StdinLoginPrompt {
    reader: io::BufReader<io::Stdin>,
}

impl StdinLoginPrompt {
    pub(crate) fn new() -> Self {
        Self {
            reader: io::BufReader::new(io::stdin()),
        }
    }

    pub(super) fn read_secret(&mut self, label: &str) -> Result<Option<String>, SpotAccountError> {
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
        let label = tr(
            "Telegram 2FA password",
            "Пароль двухэтапной аутентификации Telegram",
        );
        if super::tg_prompts::interactive() {
            return super::tg_progress::input(|| {
                eprint!("{label}: ");
                let mut out = io::stderr();
                out.flush().map_err(|_| SpotAccountError::Cancelled)?;
                super::tg_auth::masked_keys(&mut out).map_err(|_| SpotAccountError::Cancelled)
            });
        }
        self.read_line_prompt(label)
    }
}

use super::tg_auth::{choose_storage, protect};
use super::{tg_i18n::tr, tg_ui as ui};

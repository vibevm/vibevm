//! `vibe tg` account manager command (`PROP-080#TG-ACCOUNT`, `#TG-DEFAULT`, `#TG-CACHE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-080#TG-ACCOUNT");

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;
use vibe_core::{GlobalRegistryConfig, manifest::RegistrySection};
use vibe_registry::spot::accounts::{
    AccountManager, DeleteDefaultOutcome, LiveSessionState, LoginPrompt, LogoutReport,
    PLAINTEXT_CACHE_NOTICE, RenameReport, SpotAccountError,
};
use vibe_registry::spot::manager::{
    SpotRepoLocalPatch, forget_spot_repo_local, list_spot_repos, update_spot_local_entry,
};
use vibe_registry::spot::transport::{
    FileMockTelegramTransport, GrammersApiConfig, GrammersTransport, PeerId, TelegramError,
    TelegramTransport,
};

use crate::cli::{TgArgs, TgCacheSubcommand, TgSpotSubcommand, TgSubcommand};
use crate::commands::secrets::admitted_settings;
use crate::output;

/// Environment variable pointing to a stateful cross-process mock Telegram state file.
pub const SPOT_MOCK_STATE_ENV: &str = "VIBE_SPOT_MOCK_STATE";

#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "ambient-env: `VIBE_SPOT_MOCK_STATE` selects the Stage 1 cross-process mock Telegram state file at the `vibe tg` CLI command composition boundary (PROP-080#TG-MOCK-FIRST)"
)]
pub(crate) fn open_spot_transport(
    settings: &Path,
    offline: bool,
) -> Result<Box<dyn TelegramTransport>> {
    if offline {
        return Err(anyhow::anyhow!("{}", TelegramError::Offline));
    }
    if let Some(path) = std::env::var_os(SPOT_MOCK_STATE_ENV)
        && !path.is_empty()
    {
        return Ok(Box::new(FileMockTelegramTransport::new(path)));
    }
    let api = GrammersApiConfig::load(settings)?;
    Ok(Box::new(GrammersTransport::new(api)?))
}

pub fn run(ctx: &output::Context, args: TgArgs, offline: bool) -> Result<()> {
    let settings = admitted_settings()?;
    let manager = AccountManager::from_settings_dir(&settings);
    let registries = load_global_registries(&settings);

    match args.command.unwrap_or(TgSubcommand::List) {
        TgSubcommand::List => run_list(ctx, &manager),
        TgSubcommand::Status { account, check } => {
            run_status(ctx, &settings, &manager, account.as_deref(), check, offline)
        }
        TgSubcommand::Login { name } => {
            run_login(ctx, &settings, &manager, name.as_deref(), offline)
        }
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
        TgSubcommand::Spot(spot) => run_spot_repo_cmd(ctx, &settings, spot.command),
    }
}

fn run_spot_repo_cmd(ctx: &output::Context, settings: &Path, cmd: TgSpotSubcommand) -> Result<()> {
    let reg_path = settings.join("registry.toml");
    match cmd {
        TgSpotSubcommand::List => {
            let repos = list_spot_repos(&reg_path)?;
            if ctx.is_json() {
                ctx.emit_json(&repos)?;
                return Ok(());
            }
            if repos.is_empty() {
                println!("No Spot repositories configured in {}.", reg_path.display());
                return Ok(());
            }
            for repo in &repos {
                let depth_label = match repo.depth {
                    None => "20 (default)".to_string(),
                    Some(0) => "0 (all)".to_string(),
                    Some(n) => n.to_string(),
                };
                println!(
                    "- {} [enabled={}, depth={}, account={}, supported={}]",
                    repo.name,
                    repo.enabled,
                    depth_label,
                    repo.account.as_deref().unwrap_or("default"),
                    repo.route_supported
                );
            }
            Ok(())
        }
        TgSpotSubcommand::SetDepth { name, depth } => {
            let updated = update_spot_local_entry(
                &reg_path,
                &name,
                &SpotRepoLocalPatch {
                    depth: Some(Some(depth)),
                    ..Default::default()
                },
            )?;
            if ctx.is_json() {
                #[derive(Serialize)]
                struct DepthJson {
                    name: String,
                    depth: u32,
                }
                ctx.emit_json(&DepthJson {
                    name: updated.name,
                    depth,
                })?;
                return Ok(());
            }
            println!(
                "Updated Spot repository `{}` depth to {depth}.",
                updated.name
            );
            Ok(())
        }
        TgSpotSubcommand::Forget { name } => {
            let removed = forget_spot_repo_local(&reg_path, &name)?;
            if ctx.is_json() {
                #[derive(Serialize)]
                struct ForgetJson {
                    name: String,
                    removed: bool,
                }
                ctx.emit_json(&ForgetJson { name, removed })?;
                return Ok(());
            }
            if removed {
                println!("Forgot local Spot repository `{name}` without contacting Telegram.");
            } else {
                println!("Spot repository `{name}` was not found in local configuration.");
            }
            Ok(())
        }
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
    if accounts.is_empty() {
        println!("No Telegram accounts logged in. Run `vibe tg login` to add one.");
        return Ok(());
    }
    for acct in &accounts {
        let marker = if acct.is_default { " (default)" } else { "" };
        let session = if acct.session_present {
            "session=present"
        } else {
            "session=missing"
        };
        println!(
            "- {}{marker} [id={}, user={}, {}, cache={} B]",
            acct.alias, acct.account_id, acct.display_name, session, acct.cache_bytes
        );
    }
    println!("Note: {PLAINTEXT_CACHE_NOTICE}");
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
            account_id: String,
            alias: String,
            user_id: String,
            display_name: String,
            live_state: Option<LiveSessionState>,
        }
        ctx.emit_json(&StatusJson {
            account_id: pinned.account_id,
            alias: pinned.alias,
            user_id: pinned.user_id,
            display_name: pinned.display_name,
            live_state: live,
        })?;
        return Ok(());
    }
    println!(
        "Account `{}` (id={}, user={}, display={})",
        pinned.alias, pinned.account_id, pinned.user_id, pinned.display_name
    );
    if let Some(state) = live {
        println!("Live session status: {state:?}");
    }
    Ok(())
}

fn run_login(
    ctx: &output::Context,
    settings: &Path,
    manager: &AccountManager,
    name: Option<&str>,
    offline: bool,
) -> Result<()> {
    if offline {
        bail!("{}", TelegramError::Offline);
    }
    if ctx.is_unattended() {
        bail!(
            "cannot run interactive `vibe tg login` in unattended mode; run interactively so credentials stay local"
        );
    }
    let transport = open_spot_transport(settings, false)?;
    let mut prompt = StdinLoginPrompt::new();
    let pinned = manager.login_interactive(name, &mut prompt, transport.as_ref())?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct LoginJson {
            account_id: String,
            alias: String,
            user_id: String,
            display_name: String,
        }
        ctx.emit_json(&LoginJson {
            account_id: pinned.account_id,
            alias: pinned.alias,
            user_id: pinned.user_id,
            display_name: pinned.display_name,
        })?;
        return Ok(());
    }
    println!(
        "Logged in Telegram account `{}` (id={}, user={}).",
        pinned.alias, pinned.account_id, pinned.display_name
    );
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
    println!(
        "Renamed account `{}` -> `{}` (id={}).",
        report.old_alias, report.new_alias, report.account_id
    );
    if !report.affected_registries.is_empty() {
        println!(
            "Affected explicit [[registry]] references (not rewritten): {}",
            report.affected_registries.join(", ")
        );
    }
    Ok(())
}

fn run_default(ctx: &output::Context, manager: &AccountManager, name: &str) -> Result<()> {
    let profile = manager.set_default(name)?;
    if ctx.is_json() {
        ctx.emit_json(&profile)?;
        return Ok(());
    }
    println!(
        "Default Telegram account is now `{}` (id={}). Sessions, caches, and registry.toml were not moved or rewritten.",
        profile.alias, profile.account_id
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
        &format!("Revoke Telegram session on server and remove local account `{name}`?"),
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
        &format!("Remove local Telegram profile `{name}` without revoking on server?"),
    )?;
    let report = manager.forget_local(name, new_default, registries)?;
    emit_logout_report(ctx, &report)
}

fn emit_logout_report(ctx: &output::Context, report: &LogoutReport) -> Result<()> {
    if ctx.is_json() {
        ctx.emit_json(report)?;
        return Ok(());
    }
    if report.revoked_on_server {
        println!(
            "Logged out `{}` (id={}): Telegram session revoked on server and local data removed.",
            report.alias, report.account_id
        );
    } else {
        println!(
            "Removed local profile `{}` (id={}): local files deleted; remote Telegram session was NOT revoked.",
            report.alias, report.account_id
        );
    }
    match &report.default_outcome {
        DeleteDefaultOutcome::Unchanged => {}
        DeleteDefaultOutcome::PromotedToSoleRemaining { alias, .. } => {
            println!("Default account automatically promoted to sole remaining account `{alias}`.");
        }
        DeleteDefaultOutcome::ReassignedToChosen { alias, .. } => {
            println!("Default account reassigned to `{alias}`.");
        }
        DeleteDefaultOutcome::NoAccountsRemaining => {
            println!("No Telegram accounts remain; the next live operation will require login.");
        }
    }
    if !report.affected_registries.is_empty() {
        println!(
            "Affected explicit [[registry]] references (not rewritten): {}",
            report.affected_registries.join(", ")
        );
    }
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
    println!(
        "Cleared {reclaimed_bytes} bytes of disposable Spot history cache. Sessions, keys, and remote chats were not touched."
    );
    Ok(())
}

fn ensure_confirmed(ctx: &output::Context, yes: bool, prompt: &str) -> Result<()> {
    if yes {
        return Ok(());
    }
    if ctx.is_unattended() || !io::stdin().is_terminal() {
        bail!("confirmation required; pass `--yes` to confirm `{prompt}`");
    }
    eprint!("{prompt} [y/N]: ");
    let _ = io::stderr().flush();
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    if matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        bail!("operation cancelled")
    }
}

struct StdinLoginPrompt {
    reader: io::BufReader<io::Stdin>,
}

impl StdinLoginPrompt {
    fn new() -> Self {
        Self {
            reader: io::BufReader::new(io::stdin()),
        }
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
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        self.read_line_prompt("Telegram phone number")
    }

    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        self.read_line_prompt("Telegram login code")
    }

    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        self.read_line_prompt("Telegram 2FA password")
    }
}

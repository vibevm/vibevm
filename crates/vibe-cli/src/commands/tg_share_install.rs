//! Install a verified single-message package using the normal placement transaction.
use super::tg::open_spot_transport;
use crate::{cli::InstallArgs, output};
use anyhow::{Result, bail};
use std::path::PathBuf;
use vibe_registry::spot::share_link::{
    TelegramMessageLink, fetch_package_with_access_source, parse_telegram_message_link,
};

pub(super) fn select(args: &InstallArgs) -> Result<Option<TelegramMessageLink>> {
    if args
        .packages
        .iter()
        .any(|s| s.starts_with("spot-telegram-i-"))
    {
        bail!("a private chat invite is not a package message link");
    }
    let link = args
        .packages
        .iter()
        .find_map(|p| parse_telegram_message_link(p));
    if link.is_some() {
        if args.packages.len() != 1 {
            bail!(
                "install one Telegram message link at a time; do not mix it with package names or mcp: arguments"
            );
        }
        if args.git.is_some()
            || args.registry.is_some()
            || args.user_project
            || args.server.is_some()
        {
            bail!(
                "a Telegram message is an explicit package source; omit conflicting source or MCP options"
            );
        }
        if args.plan_only && !args.global {
            bail!("project preview is not supported for a Telegram message link");
        }
    } else if args.access_file.is_some() || args.tg_account.is_some() {
        bail!("--access-file and --tg-account require a Telegram message share link");
    }
    Ok(link)
}
pub(super) fn run(
    ctx: &output::Context,
    args: InstallArgs,
    embedded: Option<PathBuf>,
    offline: bool,
    link: &TelegramMessageLink,
) -> Result<()> {
    let settings = super::secrets::admitted_settings()?;
    let transport = open_spot_transport(&settings, offline || args.offline)?;
    super::tg_auth::ensure_for_command(&settings, args.tg_account.as_deref(), transport.as_ref())?;
    let fetched = fetch_package_with_access_source(
        link,
        &settings,
        args.tg_account.as_deref(),
        args.access_file.as_deref(),
        offline || args.offline,
        transport.as_ref(),
    )?;
    let stage = vibe_registry::vibepkg::stage_from_fetched_message(fetched)?;
    super::repo_packages::install_from_stage(ctx, args, embedded, offline, stage)
}

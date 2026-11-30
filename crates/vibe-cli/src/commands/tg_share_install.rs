//! Install a verified single-message package using the normal placement transaction.
use super::{app::global, install, tg::open_spot_transport};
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
    mut args: InstallArgs,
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
    let cached = fetched.into_store(&vibe_registry::store::store_root()?)?;
    let r = &cached.resolved;
    let spelling = format!("{}/{}@={}", r.group, r.name, r.version);
    args.packages = vec![spelling.clone()];
    if args.global {
        let app = vibe_app::ResolvedPackage::from_cached(cached, &spelling)?;
        return global::install_with_selected(ctx, args, embedded, offline, Some(app));
    }
    let row = serde_json::from_value(
        serde_json::json!({"group":r.group,"name":r.name,"version":r.version,"kind":cached.manifest.require_package()?.kind,"content_hash":cached.content_hash,"source_url":cached.source_uri,"source_kind":"registry"}),
    )?;
    args.message_pin = Some(Box::new(row));
    install::run_direct(ctx, args, embedded, offline)
}

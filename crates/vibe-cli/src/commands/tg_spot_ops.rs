//! Explicit local and remote repository operations.
use super::*;
use std::sync::Arc;
use vibe_registry::spot::{
    manager::*,
    transport::{DecodedLivePeer, TelegramTransport},
};
pub(super) fn client(
    settings: &Path,
    path: &Path,
    name: &str,
    offline: bool,
) -> Result<(SpotCatalogClient, Arc<dyn TelegramTransport>)> {
    let reg = load_spot_registry_section(path, name)?;
    let t = open_spot_transport(settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(
        settings,
        reg.spot.as_ref().and_then(|s| s.account.as_deref()),
        t.as_ref(),
    )?;
    Ok((
        SpotCatalogClient::open(&reg, settings, t.clone(), offline, None)?,
        t,
    ))
}
pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    path: &Path,
    cmd: TgSpotSubcommand,
    offline: bool,
) -> Result<()> {
    use TgSpotSubcommand::*;
    let m = crate::commands::tg::account_manager(settings);
    let result = match cmd {
        Enable { name } => enabled(path, &name, true)?,
        LocalDisable { name } => enabled(path, &name, false)?,
        SetAccount { name, account } => {
            let account = if account == "default" {
                None
            } else {
                Some(account)
            };
            update_spot_local_entry(
                path,
                &name,
                &SpotRepoLocalPatch {
                    account: Some(account),
                    ..Default::default()
                },
            )?;
            serde_json::json!({"registry":name,"updated":true})
        }
        Init {
            name,
            chat_link,
            plain,
            export_access,
            account,
            yes,
        } => {
            let t = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(settings, account.as_deref(), t.as_ref())?;
            let a = m.resolve_account_for_op(account.as_deref())?;
            let reg = init_spot_in_existing_chat(
                &m,
                &a,
                path,
                &name,
                &chat_link,
                plain,
                export_access.as_deref(),
                account.as_deref(),
                &mut CliJoinConsent { auto_yes: yes },
                t.as_ref(),
            )?;
            serde_json::json!({"registry":reg.name,"repo_id":reg.spot.and_then(|s|s.repo_id),"initialized":true})
        }
        SetMeta { name, title, about } => {
            if title.is_none() && about.is_none() {
                bail!("supply --title or --about");
            }
            let (c, t) = client(settings, path, &name, offline)?;
            update_remote_peer_metadata(
                &c.account,
                &c.peer.id,
                title.as_deref(),
                about.as_deref(),
                offline,
                t.as_ref(),
            )?;
            serde_json::json!({"registry":name,"updated":true})
        }
        Recover { name } => {
            let (c, t) = client(settings, path, &name, offline)?;
            let generation = recover_head_pointer(&c, t.as_ref())?;
            serde_json::json!({"registry":name,"generation":generation,"recovered":true})
        }
        ExportAccess {
            name,
            path: dest,
            zip,
            post,
        } => {
            if dest.is_none() && post.is_none() {
                bail!("specify an output path or --post <chat-link>");
            }
            let reg = load_spot_registry_section(path, &name)?;
            let access = repository_access(&m, &reg)?;
            let mut share = None;
            let mut social = None;
            if let Some(link) = post {
                let t = open_spot_transport(settings, offline)?;
                let alias = reg.spot.as_ref().and_then(|s| s.account.as_deref());
                crate::commands::tg_auth::ensure_for_command(settings, alias, t.as_ref())?;
                let a = m.resolve_account_for_op(alias)?;
                let (_, p) = connect_chat(
                    &a,
                    &link,
                    &mut CliJoinConsent { auto_yes: false },
                    t.as_ref(),
                )?;
                let prefix = if let Some(user) = &p.username {
                    format!("https://t.me/{user}")
                } else {
                    if !matches!(
                        p.kind,
                        PeerKind::Supergroup | PeerKind::PrivateChannel | PeerKind::PublicChannel
                    ) {
                        bail!("this destination does not support shareable Telegram message links");
                    }
                    let id = match DecodedLivePeer::parse(&p.id) {
                        Ok(DecodedLivePeer::Channel { id, .. }) => Some(id),
                        _ => {
                            p.id.0
                                .strip_prefix("peer_")
                                .or_else(|| p.id.0.strip_prefix("ch:"))
                                .and_then(|x| x.parse::<i64>().ok())
                        }
                    }
                    .filter(|x| *x > 0)
                    .ok_or_else(|| anyhow::anyhow!("no shareable channel ID for destination"))?;
                    format!("https://t.me/c/{id}")
                };
                let bytes = access_bytes(&access, &name, zip)?;
                let msg = t.send_document(
                    &a.session,
                    &p.id,
                    if zip {
                        "spot-access.zip"
                    } else {
                        "spot-access.json"
                    },
                    if zip {
                        "application/zip"
                    } else {
                        "application/json"
                    },
                    &bytes,
                    "Spot repository access file",
                )?;
                let url = format!("{prefix}/{}", msg.local_msg_id);
                social = vibe_registry::spot::format_social_telegram_url(&url);
                share = Some(url);
            }
            if let Some(dest) = &dest {
                write_access(&access, &name, dest, zip)?;
            }
            serde_json::json!({"registry":name,"exported":dest.is_some(),"share_url":share,"social_link":social})
        }
        _ => bail!("unsupported repository operation"),
    };
    if ctx.is_json() {
        ctx.emit_json(&result)
    } else {
        println!("{result}");
        Ok(())
    }
}

fn enabled(path: &Path, name: &str, value: bool) -> Result<serde_json::Value> {
    update_spot_local_entry(
        path,
        name,
        &SpotRepoLocalPatch {
            enabled: Some(value),
            ..Default::default()
        },
    )?;
    Ok(serde_json::json!({"registry":name,"enabled":value}))
}

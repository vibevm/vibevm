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
    let title = match &cmd {
        Enable { .. } => tr("Repository enabled", "Репозиторий включён"),
        LocalDisable { .. } => tr(
            "Repository disabled locally",
            "Репозиторий отключён локально",
        ),
        SetAccount { .. } => tr(
            "Repository account changed",
            "Учётная запись репозитория изменена",
        ),
        Init { .. } => tr("Repository initialized", "Репозиторий инициализирован"),
        SetMeta { .. } => tr("Chat metadata updated", "Описание чата обновлено"),
        Recover { .. } => tr("Head pointer recovered", "Указатель на META восстановлен"),
        _ => tr(
            "Repository access exported",
            "Доступ к репозиторию экспортирован",
        ),
    };
    let file = if let ExportAccess { path, .. } = &cmd {
        path.clone()
    } else {
        None
    };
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
                bail!(
                    "{}",
                    tr("supply --title or --about", "Укажите --title или --about")
                );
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
            message,
            message_file,
            zip,
            post,
            yes,
        } => {
            if dest.is_none() && post.is_none() {
                bail!(
                    "{}",
                    tr(
                        "specify an output path or --post <chat-link>",
                        "Укажите путь для файла или --post <ссылка-на-чат>"
                    )
                );
            }
            let note =
                crate::commands::tg_message::load(message.as_deref(), message_file.as_deref())?;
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
                    &mut PostConsent {
                        yes,
                        attended: !ctx.is_json()
                            && !ctx.is_unattended()
                            && std::io::IsTerminal::is_terminal(&std::io::stdin()),
                    },
                    t.as_ref(),
                )?;
                let bytes = access_bytes(&access, &name, zip)?;
                let msg = t.send_document_formatted(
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
                    note.as_ref()
                        .map(|n| n.text.as_str())
                        .unwrap_or("Spot repository access file"),
                    note.as_ref()
                        .map(|n| n.entities.as_slice())
                        .unwrap_or_default(),
                )?;
                let prefix: Option<String> = if let Some(user) = &p.username {
                    Some(format!("https://t.me/{user}"))
                } else {
                    if !matches!(
                        p.kind,
                        PeerKind::Supergroup | PeerKind::PrivateChannel | PeerKind::PublicChannel
                    ) {
                        None
                    } else {
                        let id = match DecodedLivePeer::parse(&p.id) {
                            Ok(DecodedLivePeer::Channel { id, .. }) => Some(id),
                            _ => {
                                p.id.0
                                    .strip_prefix("peer_")
                                    .or_else(|| p.id.0.strip_prefix("ch:"))
                                    .and_then(|x| x.parse::<i64>().ok())
                            }
                        }
                        .filter(|x| *x > 0);
                        id.map(|id| format!("https://t.me/c/{id}"))
                    }
                };
                if let Some(prefix) = prefix {
                    let url = format!("{prefix}/{}", msg.local_msg_id);
                    social = vibe_registry::spot::format_social_telegram_url(&url);
                    share = Some(url);
                } else {
                    eprintln!(
                        "{}",
                        crate::output::language::warning(tr(
                            "Access file sent. This destination has no shareable message URL. Telegram Basic Groups do not support t.me/c links; use a Channel or Supergroup for a direct link.",
                            "Файл доступа отправлен. В обычных группах Telegram нет ссылок t.me/c на сообщения. Для прямой ссылки используйте канал или супергруппу."
                        ))
                    );
                }
            }
            if let Some(dest) = &dest {
                write_access(&access, &name, dest, zip)?;
            }
            serde_json::json!({"registry":name,"exported":dest.is_some(),"share_url":share,"social_link":social})
        }
        _ => bail!(
            "{}",
            tr(
                "unsupported repository operation",
                "Операция с репозиторием не поддерживается"
            )
        ),
    };
    if ctx.is_json() {
        ctx.emit_json(&result)
    } else {
        let mut fields = vec![(
            tr("Repository", "Репозиторий"),
            result["registry"].as_str().unwrap_or("—").to_owned(),
        )];
        for (key, label) in [
            ("repo_id", "ID"),
            ("share_url", tr("Share URL", "Ссылка")),
            ("social_link", tr("Social link", "Текстовая ссылка")),
        ] {
            if let Some(v) = result[key].as_str() {
                fields.push((label, v.into()));
            }
        }
        if let Some(n) = result["generation"].as_u64() {
            fields.push((tr("Generation", "Поколение META"), n.to_string()))
        }
        if let Some(path) = file {
            fields.push((tr("File", "Файл"), path.display().to_string()))
        }
        ui::done(ctx, title, &fields);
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

struct PostConsent {
    yes: bool,
    attended: bool,
}
impl JoinConsentPrompt for PostConsent {
    fn confirm_join(&mut self, title: &str, kind: PeerKind) -> Result<bool, SpotPeerError> {
        if !self.yes && !self.attended {
            return Ok(false);
        }
        CliJoinConsent { auto_yes: self.yes }.confirm_join(title, kind)
    }
}

//! One-off bare archive post; no repository enrollment, index or head mutation.
use super::*;
use vibe_registry::spot::progress::{self, Phase};
use vibe_registry::spot::{
    manager::connect_chat,
    transport::{DecodedLivePeer, PeerInfo},
    wire::{pack_package_dir, pack_package_dir_zip},
};
pub(super) fn links(
    _ctx: &output::Context,
    p: &PeerInfo,
    id: u64,
) -> (Option<String>, Option<String>) {
    let prefix = if let Some(user) = &p.username {
        Some(format!("https://t.me/{user}"))
    } else if matches!(
        p.kind,
        PeerKind::Supergroup | PeerKind::PublicChannel | PeerKind::PrivateChannel
    ) {
        let n = match DecodedLivePeer::parse(&p.id) {
            Ok(DecodedLivePeer::Channel { id, .. }) => Some(id),
            _ => {
                p.id.0
                    .strip_prefix("peer_")
                    .or_else(|| p.id.0.strip_prefix("ch:"))
                    .and_then(|s| s.parse().ok())
            }
        };
        n.filter(|x| *x > 0).map(|x| format!("https://t.me/c/{x}"))
    } else {
        None
    };
    if let Some(url) = prefix.map(|s| format!("{s}/{id}")) {
        let social = vibe_registry::spot::format_social_telegram_url(&url);
        (Some(url), social)
    } else {
        eprintln!(
            "{}",
            crate::output::language::warning(tr(
                "Access file sent or archive posted. Telegram Basic Groups do not support t.me/c links; use a Channel or Supergroup for a direct link.",
                "Файл отправлен. В обычных группах Telegram нет прямых ссылок на сообщения; используйте канал или супергруппу."
            ))
        );
        (None, None)
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    dir: &Path,
    custom_filename: Option<&str>,
    image: Option<&Path>,
    post: &str,
    zip: bool,
    message: Option<&str>,
    file: Option<&Path>,
    alias: Option<&str>,
    yes: bool,
    offline: bool,
) -> Result<()> {
    use std::io::IsTerminal;
    let m = vibe_core::manifest::Manifest::read(dir.join("vibe.toml"))?;
    let p = m.require_package()?;
    let package = format!("{}/{}@{}", p.group, p.name, p.version);
    let note = crate::commands::tg_message::load(message, file)?;
    let default = {
        let mut s = package.clone();
        if let Some(d) = p.description.as_deref().filter(|s| !s.is_empty()) {
            s.push_str(" — ");
            s.push_str(d)
        }
        let mut units = 0;
        s.chars()
            .take_while(|c| {
                units += c.len_utf16();
                units <= 1024
            })
            .collect::<String>()
    };
    let caption = note.as_ref().map(|n| n.text.as_str()).unwrap_or(&default);
    let entities = note
        .as_ref()
        .map(|n| n.entities.as_slice())
        .unwrap_or_default();
    progress::emit(Phase::PackPackage(progress::coordinate(
        p.group.as_str(),
        &p.name,
        &p.version.to_string(),
    )));
    let (bytes, sha) = if zip {
        pack_package_dir_zip(dir)?
    } else {
        pack_package_dir(dir)?
    };
    let format = if zip { "zip" } else { "tar.gz" };
    let filename = custom_filename
        .map(vibe_registry::spot::wire::validate_spot_filename)
        .transpose()?
        .unwrap_or_else(|| format!("{}-{}.{format}", p.name, p.version));
    if let Some(path) = image {
        progress::emit(Phase::PrepareImage(
            crate::commands::tg_progress::safe_basename(path),
        ));
    }
    let thumb = image
        .map(|p| crate::commands::tg_message::validate_image_file(p, true))
        .transpose()?;
    let t = open_spot_transport(settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(settings, alias, t.as_ref())?;
    let acct = crate::commands::tg::account_manager(settings).resolve_account_for_op(alias)?;
    let normalized = if let Some(handle) = post.strip_prefix('@') {
        format!("https://t.me/{handle}")
    } else if post.starts_with("t.me/") {
        format!("https://{post}")
    } else {
        post.into()
    };
    let (_, peer) = connect_chat(
        &acct,
        &normalized,
        &mut ops::PostConsent {
            yes,
            attended: !ctx.is_unattended() && !ctx.is_json() && std::io::stdin().is_terminal(),
        },
        t.as_ref(),
    )?;
    let chat = progress::peer_display_name(&peer.title, peer.username.as_deref());
    if let Some(ref c) = chat {
        progress::emit(Phase::ConnectedChat {
            repo: None,
            chat: c.clone(),
        });
    }
    progress::emit(Phase::UploadPackage {
        bytes: Some(bytes.len() as u64),
        chat: chat.clone(),
        filename: progress::safe_basename(filename.as_ref()),
        part: 1,
        total: 1,
    });
    let msg = t.send_document_with_thumb(
        &acct.session,
        &peer.id,
        &filename,
        if zip {
            "application/zip"
        } else {
            "application/gzip"
        },
        &bytes,
        caption,
        entities,
        thumb.as_deref(),
    )?;
    let (share_url, social_link) = links(ctx, &peer, msg.local_msg_id);
    let install = social_link.as_ref().map(|s| {
        format!(
            "vibe install {}{s}",
            if p.kind == vibe_core::PackageKind::App {
                "-g "
            } else {
                ""
            }
        )
    });
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"package":package,"filename":filename,"format":format,"content_sha256":sha,"message_id":msg.local_msg_id,"share_url":share_url,"social_link":social_link,"install_command":install}))
    } else {
        let mut fields = vec![
            (tr("Package", "Пакет"), package),
            (tr("File", "Файл"), filename),
            ("SHA-256", sha),
        ];
        if let Some(chat) = chat {
            fields.insert(1, (tr("Channel", "Канал"), chat));
        }
        for (k, v) in [
            (tr("Link", "Ссылка"), share_url),
            (tr("Social link", "Текстовая ссылка"), social_link),
            (tr("Install command", "Команда установки"), install),
        ] {
            if let Some(v) = v {
                fields.push((k, v))
            }
        }
        ui::done(ctx, tr("Archive posted", "Архив отправлен"), &fields);
        Ok(())
    }
}

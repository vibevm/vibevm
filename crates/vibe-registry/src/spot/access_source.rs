//! Bounded in-memory reading of Spot access files; never extract or display secrets.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS");
use super::{
    accounts::SpotAccountError,
    catalog::SpotCatalogError,
    peers::TelegramTarget,
    share_link::{TelegramMessageLink, parse_telegram_message_link},
    transport::{SessionToken, TelegramTransport},
};
use std::{
    io::{Cursor, Read},
    path::Path,
};
use vibe_core::spot::SpotAccessFile;
const LIMIT: usize = 2 * 1024 * 1024;
fn invalid(msg: &str) -> SpotAccountError {
    SpotAccountError::InvalidAccessFile(msg.into())
}
fn candidate(bytes: &[u8]) -> Option<SpotAccessFile> {
    let a: SpotAccessFile = serde_json::from_slice(bytes).ok()?;
    a.validate().ok()?;
    Some(a)
}
/// Accept one validated JSON access document, optionally packaged inside a ZIP.
pub fn extract_access_file_from_bytes(bytes: &[u8]) -> Result<SpotAccessFile, SpotAccountError> {
    crate::spot::progress::emit(crate::spot::progress::Phase::VerifyAccess);
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err(invalid("empty or oversized access file (limit 2 MiB)"));
    }
    if ![b"PK\x03\x04", b"PK\x05\x06", b"PK\x07\x08"]
        .iter()
        .any(|m| bytes.starts_with(*m))
    {
        return candidate(bytes).ok_or_else(|| invalid("invalid Spot access JSON"));
    }
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid("invalid access ZIP"))?;
    if zip.len() > 32 {
        return Err(invalid("too many entries in access ZIP"));
    }
    let mut found = None;
    let mut remaining = LIMIT;
    for i in 0..zip.len() {
        let mut e = zip
            .by_index(i)
            .map_err(|_| invalid("invalid access ZIP entry"))?;
        let name =
            std::str::from_utf8(e.name_raw()).map_err(|_| invalid("invalid access ZIP path"))?;
        let dir = e.is_dir();
        let name = if dir {
            name.strip_suffix('/').unwrap_or(name)
        } else {
            name
        };
        if name.contains('\\') || name.contains(':') || vibe_safefs::split_relative(name).is_err() {
            return Err(invalid("unsafe path in access ZIP"));
        }
        let kind = e.unix_mode().unwrap_or(0) & 0o170000;
        if kind != 0 && kind != if dir { 0o040000 } else { 0o100000 } {
            return Err(invalid("links or special entries in access ZIP"));
        }
        if dir {
            if e.size() != 0 {
                return Err(invalid("invalid access ZIP directory"));
            }
            continue;
        }
        let junk = name.starts_with("__MACOSX/");
        let declared = e.size();
        if declared > remaining as u64 {
            return Err(invalid("expanded access ZIP exceeds 2 MiB"));
        }
        let mut buf = Vec::new();
        e.by_ref()
            .take(remaining as u64 + 1)
            .read_to_end(&mut buf)
            .map_err(|_| invalid("unreadable access ZIP entry"))?;
        if buf.len() as u64 != declared || buf.len() > remaining {
            return Err(invalid("invalid access ZIP entry size"));
        }
        remaining -= buf.len();
        if !junk
            && let Some(a) = candidate(&buf)
            && found.replace(a).is_some()
        {
            return Err(invalid(
                "ambiguous access ZIP: more than one valid access file",
            ));
        }
    }
    found.ok_or_else(|| invalid("no valid Spot access file in ZIP"))
}
pub(crate) fn read_local(path: &Path) -> Result<SpotAccessFile, SpotAccountError> {
    let file = std::fs::File::open(path).map_err(|_| invalid("cannot open access file"))?;
    let mut buf = Vec::new();
    file.take(LIMIT as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|_| invalid("cannot read access file"))?;
    extract_access_file_from_bytes(&buf)
}
/// Fetch only the selected attachment, under the caller's already resolved session.
pub fn fetch_access_file_from_message_link(
    link: &TelegramMessageLink,
    session: &SessionToken,
    t: &dyn TelegramTransport,
) -> Result<SpotAccessFile, SpotCatalogError> {
    if parse_telegram_message_link(&link.canonical_url).as_ref() != Some(link) {
        return Err(invalid("invalid access message link").into());
    }
    crate::spot::progress::emit(crate::spot::progress::Phase::DownloadAccess);
    let peer = match &link.target {
        TelegramTarget::PublicUsername(name) => t.resolve_public_peer(session, name)?,
        TelegramTarget::PrivateChannelId(id) => t.resolve_channel_by_id(session, *id)?,
        _ => return Err(invalid("invalid access message target").into()),
    };
    if !peer.kind.is_supported_for_spot() {
        return Err(invalid("unsupported access message peer").into());
    }
    if let Some(chat) =
        crate::spot::progress::peer_display_name(&peer.title, peer.username.as_deref())
    {
        crate::spot::progress::emit(crate::spot::progress::Phase::ConnectedChat {
            repo: None,
            chat,
        });
    }
    let doc = t
        .get_message_by_id(session, &peer.id, link.msg_id)?
        .filter(|m| m.local_msg_id == link.msg_id)
        .and_then(|m| m.document)
        .ok_or_else(|| invalid("no access file attached to message"))?;
    if !(1..=LIMIT).contains(&doc.size_bytes) {
        return Err(invalid("empty or oversized access attachment (limit 2 MiB)").into());
    }
    let bytes = t.download_document_limited(session, &peer.id, &doc.doc_id, LIMIT)?;
    if bytes.len() != doc.size_bytes {
        return Err(invalid("access attachment size changed").into());
    }
    Ok(extract_access_file_from_bytes(&bytes)?)
}
/// Load local JSON/ZIP or a Telegram attachment; offline never consults the transport.
pub fn load_access_file_from_source(
    source: &str,
    session: &SessionToken,
    offline: bool,
    t: &dyn TelegramTransport,
) -> Result<SpotAccessFile, SpotCatalogError> {
    if let Some(link) = parse_telegram_message_link(source) {
        if offline {
            return Err(SpotCatalogError::OfflineCacheMiss);
        }
        fetch_access_file_from_message_link(&link, session, t)
    } else {
        Ok(read_local(Path::new(source))?)
    }
}

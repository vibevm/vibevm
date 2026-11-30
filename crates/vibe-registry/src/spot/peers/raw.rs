//! Raw documents have no vbSp header. Match public metadata, then verify the actual bytes.
use super::{SpotHeadPointer, SpotPeerError};
use crate::spot::{
    accounts::PinnedAccount,
    transport::*,
    wire::{self, SpotMetaEntry, SpotMetaSnapshot, raw},
};
fn lookup<T>(
    a: &PinnedAccount,
    p: &PeerId,
    mid: Option<u64>,
    t: &dyn TelegramTransport,
    mut verify: impl FnMut(TelegramMessage) -> Result<Option<T>, SpotPeerError>,
) -> Result<(T, u64), SpotPeerError> {
    if let Some(id) = mid {
        let msg = t
            .get_message_by_id(&a.session, p, id)?
            .ok_or(SpotPeerError::HeadDocumentNotFound)?;
        return verify(msg)?
            .map(|v| (v, id))
            .ok_or(SpotPeerError::HeadDigestMismatch);
    }
    let mut before = None;
    for _ in 0..1024 {
        let page = t.get_history_page(&a.session, p, before, 100)?;
        let next = page.messages.iter().map(|m| m.local_msg_id).min();
        for m in page.messages {
            let id = m.local_msg_id;
            if let Some(v) = verify(m)? {
                return Ok((v, id));
            }
        }
        if !page.has_more || next.is_none() || next == before {
            break;
        }
        before = next;
    }
    Err(SpotPeerError::HeadDocumentNotFound)
}
pub(crate) fn head(
    a: &PinnedAccount,
    p: &PeerInfo,
    ptr: &SpotHeadPointer,
    repo: Option<&str>,
    t: &dyn TelegramTransport,
) -> Result<(SpotMetaSnapshot, String, Vec<u64>), SpotPeerError> {
    if ptr.part_count != 1 {
        return Err(SpotPeerError::HeadDigestMismatch);
    }
    let ((snap, sha), id) = lookup(
        a,
        &p.id,
        ptr.msg_id
            .filter(|_| !p.kind.uses_per_account_message_ids()),
        t,
        |m| {
            let Some(d) = m.document.filter(|d| {
                d.filename == raw::META_NAME
                    && d.mime_type == "application/json"
                    && d.size_bytes <= raw::META_LIMIT
            }) else {
                return Ok(None);
            };
            if !m.text.ends_with(&format!(" pub={}", ptr.pub_id)) {
                return Ok(None);
            }
            let b = t.download_document_limited(&a.session, &p.id, &d.doc_id, raw::META_LIMIT)?;
            let (snap, sha) = wire::decode_raw_meta(&b, repo)?;
            if !sha.starts_with(&ptr.doc_sha256_prefix)
                || m.text != raw::meta_caption(&snap.repo_id, &ptr.pub_id, snap.generation)
            {
                return Ok(None);
            }
            Ok(Some((snap, sha)))
        },
    )?;
    Ok((snap, sha, vec![id]))
}
pub(crate) fn archive(
    a: &PinnedAccount,
    p: &PeerInfo,
    e: &SpotMetaEntry,
    t: &dyn TelegramTransport,
) -> Result<(Vec<u8>, u64), SpotPeerError> {
    if e.part_count != 1 || e.kind != wire::SpotEntryKind::Package {
        return Err(SpotPeerError::HeadDigestMismatch);
    }
    let mid = if p.kind.uses_per_account_message_ids() {
        None
    } else {
        Some(
            e.part_locators
                .first()
                .and_then(|l| l.strip_prefix("msg:"))
                .and_then(|s| s.parse().ok())
                .ok_or(SpotPeerError::HeadDigestMismatch)?,
        )
    };
    let stem = format!("{}-{}", e.name, e.version);
    lookup(a, &p.id, mid, t, |m| {
        let Some(d) = m.document else { return Ok(None) };
        if !((d.filename == format!("{stem}.tar.gz") && d.mime_type == "application/gzip")
            || (d.filename == format!("{stem}.zip") && d.mime_type == "application/zip"))
        {
            return Ok(None);
        }
        let b = t.download_document_limited(
            &a.session,
            &p.id,
            &d.doc_id,
            wire::MAX_ENCRYPTED_TOTAL_BYTES,
        )?;
        Ok((raw::digest(&b) == e.doc_sha256).then_some(b))
    })
}

//! Two-reader authenticated META head resolution and portable publication part
//! fetching across channels, supergroups, and basic groups
//! (`PROP-086#SPOT-HEAD`, `PROP-087#WIRE-INDEX`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-HEAD");

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::transport::{PeerId, PeerInfo, TelegramError, TelegramMessage, TelegramTransport};
use crate::spot::wire::{
    SpotDocumentKind, SpotMetaSnapshot, SpotProtection, decode_document_parts, inspect_png_header,
};

use super::SpotPeerError;
use super::pointer::{SpotHeadPointer, parse_head_pointer};

const HEAD_CACHE_FILE: &str = "head.json";
const HISTORY_SCAN_PAGE_SIZE: usize = 50;

/// Authenticated META snapshot resolved from the chat's head pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedHead {
    pub raw: bool,
    pub peer: PeerInfo,
    pub pointer: SpotHeadPointer,
    pub snapshot: SpotMetaSnapshot,
    pub doc_sha256: String,
    pub part_msg_ids: Vec<u64>,
    pub stale: bool,
}

/// Persisted verified head snapshot inside `<settings>/tg/cache/<acct>/<peer>/head.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedHead {
    pub peer: PeerInfo,
    pub pointer: SpotHeadPointer,
    pub snapshot: SpotMetaSnapshot,
    pub doc_sha256: String,
    pub part_msg_ids: Vec<u64>,
}

/// Live or explicitly stale head outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadResolution {
    Current(VerifiedHead),
    StaleCache {
        head: VerifiedHead,
        live_error: String,
    },
}

/// Resolve and authenticate the current META snapshot from the peer's `about` pointer.
///
/// Works identically across public channels, private channels, supergroups, AND basic groups
/// where two independent user accounts observe different `local_msg_id` values.
#[allow(clippy::too_many_arguments)]
pub fn resolve_head(
    account: &PinnedAccount,
    peer_id: &PeerId,
    expected_repo_id: &str,
    key: impl Into<SpotProtection>,
    storage: Option<&SpotStorageLayout>,
    known_min_generation: Option<u64>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<VerifiedHead, SpotPeerError> {
    let key = key.into();
    if offline {
        let cached = load_cached_head(storage, &account.account_id, peer_id, &key)?
            .ok_or(SpotPeerError::OfflineCacheMiss)?;
        cached.snapshot.validate(Some(expected_repo_id))?;
        check_rollback(known_min_generation, cached.snapshot.generation)?;
        return Ok(VerifiedHead {
            raw: key.is_raw(),
            peer: cached.peer,
            pointer: cached.pointer,
            snapshot: cached.snapshot,
            doc_sha256: cached.doc_sha256,
            part_msg_ids: cached.part_msg_ids,
            stale: false,
        });
    }

    let peer = transport.get_peer_info(&account.session, peer_id)?;
    if !peer.kind.is_supported_for_spot() {
        return Err(SpotPeerError::DirectDialogUnsupported);
    }
    let pointer = parse_head_pointer(&peer.about, peer_id)?;

    let (snapshot, doc_sha256, part_msg_ids) = if key.is_raw() {
        super::raw::head(account, &peer, &pointer, Some(expected_repo_id), transport)?
    } else {
        let (png_parts, part_msg_ids) =
            collect_meta_parts(account, &peer, &pointer, Some(expected_repo_id), transport)?;
        let part_slices: Vec<&[u8]> = png_parts.iter().map(Vec::as_slice).collect();
        let decoded = decode_document_parts(
            &part_slices,
            &key,
            Some(expected_repo_id),
            Some(&pointer.pub_id),
            Some(SpotDocumentKind::Meta),
        )?;
        if decoded.pub_id != pointer.pub_id
            || !decoded.doc_sha256.starts_with(&pointer.doc_sha256_prefix)
        {
            return Err(SpotPeerError::HeadDigestMismatch);
        }
        let snapshot =
            SpotMetaSnapshot::from_json_bytes(&decoded.plaintext, Some(expected_repo_id))?;
        (snapshot, decoded.doc_sha256, part_msg_ids)
    };
    check_rollback(known_min_generation, snapshot.generation)?;

    let verified = VerifiedHead {
        raw: key.is_raw(),
        peer: peer.clone(),
        pointer: pointer.clone(),
        snapshot: snapshot.clone(),
        doc_sha256: doc_sha256.clone(),
        part_msg_ids: part_msg_ids.clone(),
        stale: false,
    };
    save_cached_head(
        storage,
        &account.account_id,
        peer_id,
        &key,
        &CachedHead {
            peer,
            pointer,
            snapshot,
            doc_sha256,
            part_msg_ids,
        },
    )?;
    Ok(verified)
}

/// Resolve live head, explicitly falling back to the last verified cache (marked `stale = true`)
/// if the live pointer is broken/deleted/unreachable, instead of returning an empty catalog.
#[allow(clippy::too_many_arguments)]
pub fn resolve_head_with_stale_fallback(
    account: &PinnedAccount,
    peer_id: &PeerId,
    expected_repo_id: &str,
    key: impl Into<SpotProtection>,
    storage: Option<&SpotStorageLayout>,
    known_min_generation: Option<u64>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<HeadResolution, SpotPeerError> {
    let key = key.into();
    match resolve_head(
        account,
        peer_id,
        expected_repo_id,
        &key,
        storage,
        known_min_generation,
        offline,
        transport,
    ) {
        Ok(head) => Ok(HeadResolution::Current(head)),
        Err(err) if !offline => {
            if let Some(cached) = load_cached_head(storage, &account.account_id, peer_id, &key)? {
                cached.snapshot.validate(Some(expected_repo_id))?;
                return Ok(HeadResolution::StaleCache {
                    head: VerifiedHead {
                        raw: key.is_raw(),
                        peer: cached.peer,
                        pointer: cached.pointer,
                        snapshot: cached.snapshot,
                        doc_sha256: cached.doc_sha256,
                        part_msg_ids: cached.part_msg_ids,
                        stale: true,
                    },
                    live_error: err.to_string(),
                });
            }
            Err(err)
        }
        Err(err) => Err(err),
    }
}

/// Fetch all PNG document parts for a publication (`pub_id`) under `account`'s own view of `peer`.
///
/// Supports direct `msg:<id>` locators for channels/supergroups AND portable `pub:<id>`
/// history lookup for basic groups where per-account message IDs differ.
pub fn fetch_publication_parts(
    account: &PinnedAccount,
    peer: &PeerInfo,
    expected_repo_id: &str,
    pub_id: &str,
    expected_part_count: u16,
    part_locators: &[String],
    transport: &dyn TelegramTransport,
) -> Result<(Vec<Vec<u8>>, Vec<u64>), SpotPeerError> {
    if !peer.kind.uses_per_account_message_ids() {
        let direct_ids: Vec<u64> = part_locators
            .iter()
            .filter_map(|loc| loc.strip_prefix("msg:").and_then(|n| n.parse::<u64>().ok()))
            .collect();
        if direct_ids.len() == usize::from(expected_part_count) {
            let mut by_index: BTreeMap<u16, (Vec<u8>, u64)> = BTreeMap::new();
            for mid in direct_ids {
                if let Some(msg) = transport.get_message_by_id(&account.session, &peer.id, mid)?
                    && let Some(doc) = msg.document
                {
                    let bytes =
                        transport.download_document(&account.session, &peer.id, &doc.doc_id)?;
                    if let Ok(summary) = inspect_png_header(&bytes)
                        && summary.header.repo_id == expected_repo_id
                        && summary.header.pub_id == pub_id
                        && summary.header.part_count == expected_part_count
                    {
                        by_index
                            .entry(summary.header.part_index)
                            .or_insert((bytes, mid));
                    }
                }
            }
            if by_index.len() == usize::from(expected_part_count) {
                let mut pngs = Vec::with_capacity(by_index.len());
                let mut mids = Vec::with_capacity(by_index.len());
                for (_, (bytes, mid)) in by_index {
                    pngs.push(bytes);
                    mids.push(mid);
                }
                return Ok((pngs, mids));
            }
        }
    }
    scan_history_for_publication(
        account,
        &peer.id,
        Some(expected_repo_id),
        pub_id,
        expected_part_count,
        None,
        transport,
    )
}

/// Bootstrap only from the META identified by the current peer description.
/// The repo ID is read from the checksummed multipart envelope, never from a caption.
pub fn discover_plain_head(
    account: &PinnedAccount,
    peer: &PeerInfo,
    transport: &dyn TelegramTransport,
) -> Result<SpotMetaSnapshot, SpotPeerError> {
    let pointer = parse_head_pointer(&peer.about, &peer.id)?;
    let (pngs, _) = collect_meta_parts(account, peer, &pointer, None, transport)?;
    let slices: Vec<_> = pngs.iter().map(Vec::as_slice).collect();
    let decoded = decode_document_parts(
        &slices,
        SpotProtection::Plain,
        None,
        Some(&pointer.pub_id),
        Some(SpotDocumentKind::Meta),
    )?;
    if !decoded.doc_sha256.starts_with(&pointer.doc_sha256_prefix)
        || decoded.part_count != pointer.part_count
    {
        return Err(SpotPeerError::HeadDigestMismatch);
    }
    Ok(SpotMetaSnapshot::from_json_bytes(
        &decoded.plaintext,
        Some(&decoded.repo_id),
    )?)
}

fn collect_meta_parts(
    account: &PinnedAccount,
    peer: &PeerInfo,
    pointer: &SpotHeadPointer,
    expected_repo_id: Option<&str>,
    transport: &dyn TelegramTransport,
) -> Result<(Vec<Vec<u8>>, Vec<u64>), SpotPeerError> {
    if !peer.kind.uses_per_account_message_ids()
        && pointer.part_count == 1
        && let Some(mid) = pointer.msg_id
    {
        let Some(msg) = transport.get_message_by_id(&account.session, &peer.id, mid)? else {
            return Err(SpotPeerError::HeadDocumentNotFound);
        };
        let Some(doc) = msg.document else {
            return Err(SpotPeerError::HeadDocumentNotFound);
        };
        let bytes = transport.download_document(&account.session, &peer.id, &doc.doc_id)?;
        let summary = inspect_png_header(&bytes)?;
        if expected_repo_id.is_some_and(|id| summary.header.repo_id != id)
            || summary.header.pub_id != pointer.pub_id
            || summary.header.kind != SpotDocumentKind::Meta
        {
            return Err(SpotPeerError::HeadDigestMismatch);
        }
        return Ok((vec![bytes], vec![mid]));
    }
    scan_history_for_publication(
        account,
        &peer.id,
        expected_repo_id,
        &pointer.pub_id,
        pointer.part_count,
        Some(SpotDocumentKind::Meta),
        transport,
    )
}

fn scan_history_for_publication(
    account: &PinnedAccount,
    peer_id: &PeerId,
    expected_repo_id: Option<&str>,
    pub_id: &str,
    expected_part_count: u16,
    expected_kind: Option<SpotDocumentKind>,
    transport: &dyn TelegramTransport,
) -> Result<(Vec<Vec<u8>>, Vec<u64>), SpotPeerError> {
    let mut before_id: Option<u64> = None;
    let mut by_index: BTreeMap<u16, (Vec<u8>, u64)> = BTreeMap::new();
    let mut saw_any_message = false;

    loop {
        let page = transport.get_history_page(
            &account.session,
            peer_id,
            before_id,
            HISTORY_SCAN_PAGE_SIZE,
        )?;
        if page.messages.is_empty() {
            break;
        }
        saw_any_message = true;
        let mut oldest_in_page = u64::MAX;
        for msg in &page.messages {
            oldest_in_page = oldest_in_page.min(msg.local_msg_id);
            try_collect_part(
                account,
                peer_id,
                msg,
                expected_repo_id,
                pub_id,
                expected_part_count,
                expected_kind,
                transport,
                &mut by_index,
            )?;
            if by_index.len() == usize::from(expected_part_count) {
                break;
            }
        }
        if by_index.len() == usize::from(expected_part_count) || !page.has_more {
            break;
        }
        if oldest_in_page == u64::MAX || Some(oldest_in_page) == before_id {
            break;
        }
        before_id = Some(oldest_in_page);
    }

    if by_index.len() != usize::from(expected_part_count) {
        if !saw_any_message {
            return Err(SpotPeerError::PriorHistoryUnavailable);
        }
        return Err(SpotPeerError::HeadDocumentNotFound);
    }
    let mut pngs = Vec::with_capacity(by_index.len());
    let mut mids = Vec::with_capacity(by_index.len());
    for (_, (bytes, mid)) in by_index {
        pngs.push(bytes);
        mids.push(mid);
    }
    Ok((pngs, mids))
}

#[allow(clippy::too_many_arguments)]
fn try_collect_part(
    account: &PinnedAccount,
    peer_id: &PeerId,
    msg: &TelegramMessage,
    expected_repo_id: Option<&str>,
    pub_id: &str,
    expected_part_count: u16,
    expected_kind: Option<SpotDocumentKind>,
    transport: &dyn TelegramTransport,
    by_index: &mut BTreeMap<u16, (Vec<u8>, u64)>,
) -> Result<(), SpotPeerError> {
    let Some(doc) = &msg.document else {
        return Ok(());
    };
    let bytes = match transport.download_document(&account.session, peer_id, &doc.doc_id) {
        Ok(b) => b,
        Err(TelegramError::NotFound) => return Ok(()),
        Err(e) => return Err(SpotPeerError::Transport(e)),
    };
    let Ok(summary) = inspect_png_header(&bytes) else {
        return Ok(());
    };
    if expected_repo_id.is_some_and(|id| summary.header.repo_id != id)
        || summary.header.pub_id != pub_id
        || summary.header.part_count != expected_part_count
    {
        return Ok(());
    }
    if let Some(kind) = expected_kind
        && summary.header.kind != kind
    {
        return Ok(());
    }
    by_index
        .entry(summary.header.part_index)
        .or_insert((bytes, msg.local_msg_id));
    Ok(())
}

fn check_rollback(known_min: Option<u64>, observed: u64) -> Result<(), SpotPeerError> {
    if let Some(min) = known_min
        && observed < min
    {
        return Err(SpotPeerError::HeadRollbackDetected {
            known_generation: min,
            observed_generation: observed,
        });
    }
    Ok(())
}

fn load_cached_head(
    storage: Option<&SpotStorageLayout>,
    account_id: &str,
    peer_id: &PeerId,
    key: &SpotProtection,
) -> Result<Option<CachedHead>, SpotPeerError> {
    let Some(layout) = storage else {
        return Ok(None);
    };
    let Some(bytes) = layout.read_peer_cache_file(account_id, peer_id, head_cache_file(key))?
    else {
        return Ok(None);
    };
    let cached: CachedHead =
        serde_json::from_slice(&bytes).map_err(|_| SpotPeerError::HeadPointerMalformed)?;
    Ok(Some(cached))
}

fn save_cached_head(
    storage: Option<&SpotStorageLayout>,
    account_id: &str,
    peer_id: &PeerId,
    key: &SpotProtection,
    cached: &CachedHead,
) -> Result<(), SpotPeerError> {
    let Some(layout) = storage else {
        return Ok(());
    };
    let bytes = serde_json::to_vec(cached).map_err(|_| SpotPeerError::HeadPointerMalformed)?;
    layout.write_peer_cache_file(account_id, peer_id, head_cache_file(key), &bytes)?;
    Ok(())
}

fn head_cache_file(key: &SpotProtection) -> &'static str {
    match key {
        SpotProtection::Encrypted(_) => HEAD_CACHE_FILE,
        SpotProtection::Plain => "plain-head.json",
        SpotProtection::Raw => "raw-head.json",
    }
}

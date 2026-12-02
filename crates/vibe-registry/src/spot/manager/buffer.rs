//! Package buffer projection strictly over publications evidenced inside the
//! loaded Telegram history window (`PROP-088#UI-BUFFER`).
//!
//! Guarantees:
//! - Only publications evidenced inside `window.messages` appear as rows;
//! - META posts (current and historical) and chatter/unrelated PNGs are hidden;
//! - Multipart evidence is grouped into ONE row per `pub_id`;
//! - Split boundary publications and unindexed posts are flagged non-installable;
//! - Inspecting a redirect shows its target metadata WITHOUT following the chain.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-BUFFER");

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use vibe_core::spot::SpotTransportKind;

use crate::spot::accounts::PinnedAccount;
use crate::spot::catalog::{HistoryScanStatus, HistoryWindowSnapshot};
use crate::spot::peers::{VerifiedHead, fetch_publication_parts};
use crate::spot::resolve::{DecodedSpotMessage, decode_and_classify_publication, scan_message_png};
use crate::spot::transport::{PeerId, PeerInfo, TelegramError, TelegramTransport};
use crate::spot::wire::{SpotDocumentKind, SpotEntryKind, SpotKey, SpotMetaEntry};

use super::SpotManagerError;

/// Discovery & index status of one row inside the package manager buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BufferRowStatus {
    /// Indexed in the current verified META and all parts are evidenced in the window.
    Installable,
    /// Multipart publication split across the window boundary (not all parts evidenced).
    IncompleteBoundary {
        observed_parts: u16,
        expected_parts: u16,
    },
    /// Evidenced in chat history, but NOT present in the current verified META snapshot.
    Unindexed { reason: String },
}

/// Non-following inspection preview of a redirect publication (`PROP-088#UI-BUFFER`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferRedirectPreview {
    pub target_type: SpotTransportKind,
    pub target_locator: String,
    pub target_pub_id: Option<String>,
    pub expected_doc_sha256: String,
    pub expected_content_sha256: String,
}

/// One grouped publication row visible in the package manager buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredPackageRow {
    pub pub_id: String,
    pub kind: SpotEntryKind,
    pub group: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub content_sha256: Option<String>,
    pub doc_sha256: Option<String>,
    pub description: Option<String>,
    pub expected_parts: u16,
    pub evidenced_part_indices: Vec<u16>,
    pub evidenced_msg_ids: Vec<u64>,
    pub status: BufferRowStatus,
    pub installable: bool,
}

/// Projected package buffer for one Spot repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageBufferProjection {
    pub repo_name: String,
    pub account_alias: String,
    pub configured_depth: Option<u32>,
    pub scanned_message_count: usize,
    pub discovered_version_count: usize,
    pub full_index_version_count: Option<usize>,
    pub history_status: HistoryScanStatus,
    pub head_stale: bool,
    pub rows: Vec<DiscoveredPackageRow>,
}

struct WindowEvidence {
    kind: SpotEntryKind,
    expected_parts: u16,
    part_indices: BTreeSet<u16>,
    msg_ids: Vec<u64>,
}

/// Project the package manager buffer strictly from `window.messages` and optional `head`.
///
/// A full `head` snapshot enriches evidenced rows with coordinates/digests/installability
/// status, but NEVER adds out-of-window packages into `rows`!
#[allow(clippy::too_many_arguments)]
pub fn project_package_buffer(
    repo_name: &str,
    account: &PinnedAccount,
    peer_id: &PeerId,
    repo_id: &str,
    window: &HistoryWindowSnapshot,
    head: Option<&VerifiedHead>,
    transport: Option<&dyn TelegramTransport>,
) -> Result<PackageBufferProjection, SpotManagerError> {
    let entries_by_pub: BTreeMap<&str, &SpotMetaEntry> = head
        .map(|h| {
            h.snapshot
                .entries
                .iter()
                .map(|e| (e.pub_id.as_str(), e))
                .collect()
        })
        .unwrap_or_default();

    // Fast map from `msg:<id>` locators in current META (avoids downloading PNGs when possible).
    let mut msg_locator_map: BTreeMap<u64, (&SpotMetaEntry, u16)> = BTreeMap::new();
    if let Some(h) = head
        && !h.peer.kind.uses_per_account_message_ids()
    {
        for entry in &h.snapshot.entries {
            for (idx, loc) in entry.part_locators.iter().enumerate() {
                if let Some(mid) = loc.strip_prefix("msg:").and_then(|n| n.parse::<u64>().ok()) {
                    msg_locator_map.insert(mid, (entry, idx as u16));
                }
            }
        }
    }

    let head_meta_mids: BTreeSet<u64> = head
        .map(|h| h.part_msg_ids.iter().copied().collect())
        .unwrap_or_default();

    let mut evidence: BTreeMap<String, WindowEvidence> = BTreeMap::new();

    for msg in &window.messages {
        // Hide known current META messages immediately.
        if head_meta_mids.contains(&msg.local_msg_id) {
            continue;
        }
        // Ignore pure text chatter without document attachments.
        let Some(doc) = &msg.document else {
            continue;
        };

        // Fast-path match against current META's `msg:<id>` locators.
        if let Some((entry, part_idx)) = msg_locator_map.get(&msg.local_msg_id) {
            let slot = evidence
                .entry(entry.pub_id.clone())
                .or_insert_with(|| WindowEvidence {
                    kind: entry.kind,
                    expected_parts: entry.part_count,
                    part_indices: BTreeSet::new(),
                    msg_ids: Vec::new(),
                });
            slot.part_indices.insert(*part_idx);
            slot.msg_ids.push(msg.local_msg_id);
            continue;
        }

        if head.is_some_and(|h| h.raw) {
            // Basic groups assign reader-local IDs. A filename is only a candidate, not proof.
            if head.is_some_and(|h| h.peer.kind.uses_per_account_message_ids())
                && let Some(t) = transport
                && matches!(
                    doc.mime_type.as_str(),
                    "application/gzip" | "application/zip"
                )
            {
                let b = t.download_document_limited(
                    &account.session,
                    peer_id,
                    &doc.doc_id,
                    crate::spot::wire::MAX_ENCRYPTED_TOTAL_BYTES,
                )?;
                let digest = crate::spot::wire::raw::digest(&b);
                if let Some(e) = entries_by_pub
                    .values()
                    .find(|e| e.kind == SpotEntryKind::Package && e.doc_sha256 == digest)
                {
                    evidence
                        .entry(e.pub_id.clone())
                        .or_insert_with(|| WindowEvidence {
                            kind: e.kind,
                            expected_parts: 1,
                            part_indices: BTreeSet::from([0]),
                            msg_ids: vec![msg.local_msg_id],
                        });
                }
            }
            continue;
        }
        // Otherwise inspect the PNG's authenticated vbSp header (if transport available)
        // to hide historical META generations and unrelated images, and detect unindexed posts.
        let Some(tr) = transport else {
            continue;
        };
        let bytes = match tr.download_document(&account.session, peer_id, &doc.doc_id) {
            Ok(b) => b,
            Err(TelegramError::NotFound | TelegramError::Offline) => continue,
            Err(other) => return Err(SpotManagerError::Transport(other)),
        };
        let Some(summary) = scan_message_png(&bytes) else {
            // Unrelated PNG image (no vbSp chunk) -> hidden cleanly.
            continue;
        };
        if summary.header.repo_id != repo_id {
            continue;
        }
        let entry_kind = match summary.header.kind {
            // Hide ALL META generations (current or historical)!
            SpotDocumentKind::Meta => continue,
            SpotDocumentKind::Package => SpotEntryKind::Package,
            SpotDocumentKind::Redirect => SpotEntryKind::Redirect,
        };
        let slot = evidence
            .entry(summary.header.pub_id.clone())
            .or_insert_with(|| WindowEvidence {
                kind: entry_kind,
                expected_parts: summary.header.part_count,
                part_indices: BTreeSet::new(),
                msg_ids: Vec::new(),
            });
        slot.part_indices.insert(summary.header.part_index);
        slot.msg_ids.push(msg.local_msg_id);
    }

    let mut rows = Vec::with_capacity(evidence.len());
    for (pub_id, ev) in evidence {
        let evidenced_part_indices: Vec<u16> = ev.part_indices.iter().copied().collect();
        let observed_parts = evidenced_part_indices.len() as u16;
        if let Some(entry) = entries_by_pub.get(pub_id.as_str()) {
            let (status, installable) = if observed_parts == entry.part_count {
                (BufferRowStatus::Installable, true)
            } else {
                (
                    BufferRowStatus::IncompleteBoundary {
                        observed_parts,
                        expected_parts: entry.part_count,
                    },
                    false,
                )
            };
            rows.push(DiscoveredPackageRow {
                pub_id,
                kind: entry.kind,
                group: Some(entry.group.clone()),
                name: Some(entry.name.clone()),
                version: Some(entry.version.clone()),
                content_sha256: Some(entry.content_sha256.clone()),
                doc_sha256: Some(entry.doc_sha256.clone()),
                description: entry.description.clone(),
                expected_parts: entry.part_count,
                evidenced_part_indices,
                evidenced_msg_ids: ev.msg_ids,
                status,
                installable,
            });
        } else {
            let reason = if head.is_some() {
                "evidenced in chat history but not indexed in current META".into()
            } else {
                "current verified META is unavailable".into()
            };
            rows.push(DiscoveredPackageRow {
                pub_id,
                kind: ev.kind,
                group: None,
                name: None,
                version: None,
                content_sha256: None,
                doc_sha256: None,
                description: None,
                expected_parts: ev.expected_parts,
                evidenced_part_indices,
                evidenced_msg_ids: ev.msg_ids,
                status: BufferRowStatus::Unindexed { reason },
                installable: false,
            });
        }
    }

    let discovered_version_count = rows.len();
    Ok(PackageBufferProjection {
        repo_name: repo_name.to_string(),
        account_alias: account.alias.clone(),
        configured_depth: window.configured_depth,
        scanned_message_count: window.scanned_message_count,
        discovered_version_count,
        full_index_version_count: head.map(|h| h.snapshot.entries.len()),
        history_status: window.status.clone(),
        head_stale: head.is_some_and(|h| h.stale),
        rows,
    })
}

/// Inspect a redirect row's destination metadata WITHOUT following the redirect target.
pub fn inspect_buffer_redirect(
    account: &PinnedAccount,
    peer: &PeerInfo,
    repo_id: &str,
    key: &SpotKey,
    row: &DiscoveredPackageRow,
    part_locators: &[String],
    transport: &dyn TelegramTransport,
) -> Result<BufferRedirectPreview, SpotManagerError> {
    let (pngs, _) = fetch_publication_parts(
        account,
        peer,
        repo_id,
        &row.pub_id,
        row.expected_parts,
        part_locators,
        transport,
    )?;
    let slices: Vec<&[u8]> = pngs.iter().map(Vec::as_slice).collect();
    match decode_and_classify_publication(
        &slices,
        key,
        repo_id,
        Some(&row.pub_id),
        None,
        Some(SpotEntryKind::Redirect),
        true,
    )
    .map_err(|e| SpotManagerError::Catalog(crate::spot::catalog::SpotCatalogError::Resolve(e)))?
    {
        DecodedSpotMessage::Redirect { payload, .. } => Ok(BufferRedirectPreview {
            target_type: payload.target_type,
            target_locator: payload.target_locator,
            target_pub_id: payload.target_pub_id,
            expected_doc_sha256: payload.expected_doc_sha256,
            expected_content_sha256: payload.expected_content_sha256,
        }),
        _ => Err(SpotManagerError::RegistryConfig(
            "selected publication is not a redirect document".into(),
        )),
    }
}

//! Secret-free local operation receipts and Telegram write reconciliation after
//! `TimeoutAfterWrite` (`PROP-086#SPOT-RECOVERY`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RECOVERY");

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::transport::{PeerId, TelegramError, TelegramTransport};
use crate::spot::wire::{SpotDocumentKind, inspect_png_header};

use super::SpotPublishError;

const RECONCILE_SCAN_LIMIT: usize = 64;

/// Secret-free local receipt for resuming remote repo creation without creating a second chat.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRepoReceipt {
    #[serde(default)]
    pub plain: bool,
    #[serde(default)]
    pub raw: bool,
    pub op_id: String,
    pub alias: String,
    pub repo_id: String,
    pub peer_id: Option<PeerId>,
    pub key_ref: Option<String>,
    pub initial_meta_pub_id: Option<String>,
    pub initial_meta_doc_sha256: Option<String>,
    pub initial_meta_msg_ids: Vec<u64>,
    pub head_set: bool,
}

/// Secret-free local receipt for reconciling package upload & indexing across timeouts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishReceipt {
    #[serde(default)]
    pub torrent: bool,
    #[serde(default)]
    pub zip: bool,
    #[serde(default)]
    pub plain: bool,
    #[serde(default)]
    pub raw: bool,
    pub op_id: String,
    pub repo_id: String,
    pub peer_id: PeerId,
    pub pub_id: String,
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
    pub doc_sha256: String,
    pub part_count: u16,
    /// `part_index -> sender local_msg_id`
    pub uploaded_parts: BTreeMap<u16, u64>,
    pub meta_pub_id: Option<String>,
    pub meta_doc_sha256: Option<String>,
    pub meta_msg_ids: Vec<u64>,
    pub indexed: bool,
}

fn create_receipt_peer() -> PeerId {
    PeerId("_create_receipts".into())
}

pub(crate) fn save_create_receipt(
    storage: &SpotStorageLayout,
    account_id: &str,
    receipt: &CreateRepoReceipt,
) -> Result<(), SpotPublishError> {
    let bytes =
        serde_json::to_vec_pretty(receipt).map_err(|e| SpotPublishError::Io(e.to_string()))?;
    storage.write_peer_cache_file(
        account_id,
        &create_receipt_peer(),
        &format!("create_{}.json", receipt.op_id),
        &bytes,
    )?;
    Ok(())
}

pub(crate) fn load_create_receipt(
    storage: &SpotStorageLayout,
    account_id: &str,
    op_id: &str,
) -> Result<Option<CreateRepoReceipt>, SpotPublishError> {
    let Some(bytes) = storage.read_peer_cache_file(
        account_id,
        &create_receipt_peer(),
        &format!("create_{op_id}.json"),
    )?
    else {
        return Ok(None);
    };
    let receipt: CreateRepoReceipt = serde_json::from_slice(&bytes)
        .map_err(|e| SpotPublishError::Io(format!("corrupt create receipt: {e}")))?;
    Ok(Some(receipt))
}

pub(crate) fn save_publish_receipt(
    storage: &SpotStorageLayout,
    account_id: &str,
    receipt: &PublishReceipt,
) -> Result<(), SpotPublishError> {
    let bytes =
        serde_json::to_vec_pretty(receipt).map_err(|e| SpotPublishError::Io(e.to_string()))?;
    storage.write_peer_cache_file(
        account_id,
        &receipt.peer_id,
        &format!("publish_{}.json", receipt.op_id),
        &bytes,
    )?;
    Ok(())
}

pub(crate) fn load_publish_receipt(
    storage: &SpotStorageLayout,
    account_id: &str,
    peer_id: &PeerId,
    op_id: &str,
) -> Result<Option<PublishReceipt>, SpotPublishError> {
    let Some(bytes) =
        storage.read_peer_cache_file(account_id, peer_id, &format!("publish_{op_id}.json"))?
    else {
        return Ok(None);
    };
    let receipt: PublishReceipt = serde_json::from_slice(&bytes)
        .map_err(|e| SpotPublishError::Io(format!("corrupt publish receipt: {e}")))?;
    Ok(Some(receipt))
}

/// Inspect recent chat history to discover PNG parts for `(repo_id, pub_id)` that Telegram
/// ALREADY accepted (for instance, before a `TimeoutAfterWrite`), preventing duplicate sends.
pub(crate) fn reconcile_sent_parts(
    account: &PinnedAccount,
    peer_id: &PeerId,
    repo_id: &str,
    pub_id: &str,
    expected_kind: SpotDocumentKind,
    transport: &dyn TelegramTransport,
) -> Result<BTreeMap<u16, u64>, SpotPublishError> {
    let mut found = BTreeMap::new();
    let page = transport.get_history_page(&account.session, peer_id, None, RECONCILE_SCAN_LIMIT)?;
    for msg in page.messages {
        let Some(doc) = msg.document else {
            continue;
        };
        let bytes = match transport.download_document(&account.session, peer_id, &doc.doc_id) {
            Ok(b) => b,
            Err(TelegramError::NotFound) => continue,
            Err(other) => return Err(SpotPublishError::Transport(other)),
        };
        let Ok(summary) = inspect_png_header(&bytes) else {
            continue;
        };
        if summary.header.repo_id == repo_id
            && summary.header.pub_id == pub_id
            && summary.header.kind == expected_kind
        {
            found
                .entry(summary.header.part_index)
                .or_insert(msg.local_msg_id);
        }
    }
    Ok(found)
}

pub(crate) fn random_id(prefix: &str) -> Result<String, SpotPublishError> {
    let mut raw = [0u8; 8];
    getrandom::fill(&mut raw).map_err(|e| SpotPublishError::Io(e.to_string()))?;
    let mut out = String::with_capacity(prefix.len() + 17);
    out.push_str(prefix);
    out.push('_');
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

//! Package-manager CRUD operations over a discovered buffer row, always mutating
//! a fresh complete META snapshot so out-of-window packages survive, and separating
//! catalog unindexing from explicit physical Telegram message deletion
//! (`PROP-088#UI-PACKAGE`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-PACKAGE");

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::publish::{
    MetaMutationReport, PublishOutcome, PublishPackageRequest, mutate_meta_remove_entry,
    mutate_meta_update_description, publish_package,
};
use crate::spot::transport::{PeerId, TelegramTransport};
use crate::spot::wire::SpotProtection;

use super::SpotManagerError;
use super::buffer::DiscoveredPackageRow;

/// Explicit preview plan for physically deleting ONLY one publication's Telegram messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalMessageDeletePlan {
    pub pub_id: String,
    pub peer_id: PeerId,
    pub msg_ids: Vec<u64>,
}

/// Actual server outcome of a physical message deletion request (distinguishes partial refusal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalDeleteOutcome {
    pub deleted: Vec<u64>,
    pub refused: Vec<u64>,
    pub fully_deleted: bool,
}

/// Publish a new package version (or presentation-only cover update) through the shared
/// publication library, preserving all out-of-window packages in fresh full META.
pub fn buffer_publish_package(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &PublishPackageRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PublishOutcome, SpotManagerError> {
    Ok(publish_package(
        account, storage, key, req, offline, transport,
    )?)
}

/// Update cover PNG and/or description of an existing coordinate without altering `content_sha256`.
#[allow(clippy::too_many_arguments)]
pub fn buffer_update_cover(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    peer_id: &PeerId,
    repo_id: &str,
    key: impl Into<SpotProtection>,
    package_dir: PathBuf,
    custom_cover_png: Option<PathBuf>,
    description: Option<String>,
    new_meta: bool,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PublishOutcome, SpotManagerError> {
    let req = PublishPackageRequest {
        torrent: None,
        filename: None,
        new_meta,
        zip: false,
        repo_id: repo_id.to_string(),
        peer_id: peer_id.clone(),
        package_dir,
        custom_cover_png,
        description,
        max_chunk_plaintext: 1024 * 1024,
        op_id: None,
        replace: false,
        delete_old: false,
        presentation_only_update: true,
    };
    Ok(publish_package(
        account, storage, key, &req, offline, transport,
    )?)
}

/// Update ONLY the description metadata of one coordinate in fresh full META.
#[allow(clippy::too_many_arguments)]
pub fn buffer_update_description(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    peer_id: &PeerId,
    repo_id: &str,
    key: impl Into<SpotProtection>,
    group: &str,
    name: &str,
    version: &str,
    new_description: Option<String>,
    new_meta: bool,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<MetaMutationReport, SpotManagerError> {
    Ok(mutate_meta_update_description(
        account,
        storage,
        peer_id,
        repo_id,
        key,
        group,
        name,
        version,
        new_description,
        new_meta,
        offline,
        transport,
    )?)
}

/// Remove one exact `(group, name, version)` coordinate from the fresh complete META snapshot.
///
/// - Preserves ALL packages outside the visible buffer window!
/// - Does NOT physically delete any Telegram messages!
/// - Removing a `redirect` row does NOT touch or delete its destination target!
#[allow(clippy::too_many_arguments)]
pub fn buffer_remove_from_index(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    peer_id: &PeerId,
    repo_id: &str,
    key: impl Into<SpotProtection>,
    group: &str,
    name: &str,
    version: &str,
    confirmed: bool,
    new_meta: bool,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<MetaMutationReport, SpotManagerError> {
    if !confirmed {
        return Err(SpotManagerError::ConfirmationMismatch {
            expected_peer_id: format!("{group}/{name}@{version}"),
        });
    }
    Ok(mutate_meta_remove_entry(
        account, storage, peer_id, repo_id, key, group, name, version, new_meta, offline, transport,
    )?)
}

/// Build an explicit deletion preview listing ONLY the selected publication's evidenced message IDs.
pub fn plan_physical_message_delete(
    peer_id: &PeerId,
    row: &DiscoveredPackageRow,
) -> PhysicalMessageDeletePlan {
    PhysicalMessageDeletePlan {
        pub_id: row.pub_id.clone(),
        peer_id: peer_id.clone(),
        msg_ids: row.evidenced_msg_ids.clone(),
    }
}

/// Separately confirmed physical deletion of ONLY the planned Telegram messages.
/// Partial refusal from Telegram is surfaced explicitly (`fully_deleted == false`).
pub fn execute_physical_message_delete(
    account: &PinnedAccount,
    plan: &PhysicalMessageDeletePlan,
    confirmed: bool,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PhysicalDeleteOutcome, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    if !confirmed {
        return Err(SpotManagerError::ConfirmationMismatch {
            expected_peer_id: plan.peer_id.0.clone(),
        });
    }
    let outcome = transport.delete_messages(&account.session, &plan.peer_id, &plan.msg_ids)?;
    let fully_deleted = outcome.refused.is_empty();
    Ok(PhysicalDeleteOutcome {
        deleted: outcome.deleted,
        refused: outcome.refused,
        fully_deleted,
    })
}

//! Fail-fast batch publication with one consolidated, verified META mutation.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use std::time::Duration;

use super::{
    SpotPublishError,
    batch_prepare::{prepare, same_coordinate},
    batch_types::*,
};
use crate::spot::{
    accounts::{PinnedAccount, SpotStorageLayout},
    pacing::{BunchPacer, PacingPolicy, TelegramBunchQueue, system_entropy},
    progress,
    transport::TelegramTransport,
    wire::{SpotMetaEntry, SpotProtection},
};

pub fn publish_batch(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &BatchPublishRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<BatchPublishOutcome, SpotPublishError> {
    publish_batch_with_sleeper(
        account,
        storage,
        key,
        req,
        offline,
        transport,
        &mut std::thread::sleep,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn publish_batch_with_repo_label(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &BatchPublishRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
    target: Option<&progress::RepoContext>,
) -> Result<BatchPublishOutcome, SpotPublishError> {
    run(
        account,
        storage,
        &key.into(),
        req,
        offline,
        transport,
        &mut std::thread::sleep,
        &mut system_entropy,
        target,
    )
}

/// The supplied sleeper handles both between-item jitter and bounded FLOOD_WAIT retries.
#[allow(clippy::too_many_arguments)]
pub fn publish_batch_with_sleeper(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &BatchPublishRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
    sleep: &mut impl FnMut(Duration),
) -> Result<BatchPublishOutcome, SpotPublishError> {
    run(
        account,
        storage,
        &key.into(),
        req,
        offline,
        transport,
        sleep,
        &mut system_entropy,
        None,
    )
}

/// Deterministic between-item pacing and RPC waits for transport tests.
#[allow(clippy::too_many_arguments)]
pub fn publish_batch_with_pacing(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &BatchPublishRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
    sleep: &mut impl FnMut(Duration),
    entropy: &mut impl FnMut() -> u64,
) -> Result<BatchPublishOutcome, SpotPublishError> {
    run(
        account,
        storage,
        &key.into(),
        req,
        offline,
        transport,
        sleep,
        entropy,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn run(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: &SpotProtection,
    req: &BatchPublishRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
    sleep: &mut impl FnMut(Duration),
    entropy: &mut impl FnMut() -> u64,
    target: Option<&progress::RepoContext>,
) -> Result<BatchPublishOutcome, SpotPublishError> {
    if offline {
        return Err(SpotPublishError::OfflineWriteForbidden);
    }
    if let Some(target) = target {
        target.read_index();
    }
    let mut prepared = prepare(account, storage, key, req, transport)?;
    let scope = if prepared.writes > 0 {
        transport.request_write_scope(&account.session, &req.peer_id, prepared.writes, 60)?
    } else {
        None
    };
    let scoped = scope.as_deref().unwrap_or(transport);
    let mut outcome = BatchPublishOutcome {
        meta_generation: prepared.head.snapshot.generation,
        meta_msg_id: prepared.head.pointer.msg_id,
        succeeded: Vec::new(),
        failed: Vec::new(),
        deleted_old_msg_ids: Vec::new(),
        cleanup_errors: Vec::new(),
    };
    let mut uploaded = Vec::new();
    let mut pacer = BunchPacer::new(
        PacingPolicy::new(req.delay_min_ms, req.delay_max_ms),
        sleep,
        entropy,
    );
    let queue = TelegramBunchQueue::new(prepared.items.iter_mut().enumerate());
    let _: crate::spot::pacing::BunchOutcome<()> = queue.process(
        &mut pacer,
        false,
        |(_, item)| progress::coordinate(&item.entry.group, &item.entry.name, &item.entry.version),
        |(index, item), _, pacer| {
            let mut sent = Vec::new();
            let result = if item.noop {
                Ok(())
            } else {
                super::batch_upload::upload(
                    account,
                    storage,
                    key,
                    req,
                    &prepared.head,
                    item,
                    &mut sent,
                    scoped,
                    pacer,
                    target,
                )
            };
            match result {
                Ok(()) => {
                    outcome.succeeded.push(BatchItemSuccess {
                        index: index + 1,
                        package_dir: item.item.package_dir.clone(),
                        group: item.entry.group.clone(),
                        name: item.entry.name.clone(),
                        version: item.entry.version.clone(),
                        pub_id: item.entry.pub_id.clone(),
                        content_sha256: item.entry.content_sha256.clone(),
                        doc_sha256: item.entry.doc_sha256.clone(),
                        part_msg_ids: sent,
                        replaced_existing: false,
                        idempotent_noop: item.noop,
                    });
                    if !item.noop {
                        uploaded.push(index);
                    }
                }
                Err(error) => {
                    if let SpotPublishError::Transport(error) = &error {
                        pacer.wait_after_error(error);
                    }
                    outcome.failed.push(BatchItemFailure {
                        index: index + 1,
                        package_dir: item.item.package_dir.clone(),
                        error: error.to_string(),
                        sent_part_msg_ids: sent,
                    });
                    return Err(());
                }
            }
            Ok(())
        },
    );
    if uploaded.is_empty() {
        return Ok(outcome);
    }
    let sent: Vec<_> = outcome
        .succeeded
        .iter()
        .flat_map(|item| item.part_msg_ids.iter().copied())
        .collect();
    let mut superseded = Vec::<SpotMetaEntry>::new();
    let mutation = super::apply_meta_mutation_with_rebase(
        account,
        storage,
        &req.peer_id,
        &req.repo_id,
        key,
        req.new_meta,
        Some(&prepared.head),
        "batch",
        &sent,
        scoped,
        |entries| {
            superseded.clear();
            for item in prepared.items.iter().filter(|item| item.noop) {
                if !entries.iter().any(|entry| entry == &item.entry) {
                    return Err(SpotPublishError::HeadDivergedConflict {
                        group: item.entry.group.clone(),
                        name: item.entry.name.clone(),
                        version: item.entry.version.clone(),
                    });
                }
            }
            // Validate every overlap first. A replace flag never overwrites a newer writer's change.
            for &index in &uploaded {
                let item = &prepared.items[index];
                let baseline = prepared
                    .head
                    .snapshot
                    .entries
                    .iter()
                    .find(|old| same_coordinate(old, &item.entry));
                let current = entries.iter().find(|old| same_coordinate(old, &item.entry));
                if let Some(current) = current {
                    let changed = baseline != Some(current);
                    if (changed && current != &item.entry)
                        || (!item.item.replace
                            && current.content_sha256 != item.entry.content_sha256)
                    {
                        return Err(SpotPublishError::HeadDivergedConflict {
                            group: item.entry.group.clone(),
                            name: item.entry.name.clone(),
                            version: item.entry.version.clone(),
                        });
                    }
                } else if baseline.is_some() {
                    return Err(SpotPublishError::HeadDivergedConflict {
                        group: item.entry.group.clone(),
                        name: item.entry.name.clone(),
                        version: item.entry.version.clone(),
                    });
                }
            }
            for &index in &uploaded {
                let item = &prepared.items[index];
                if let Some(old) = entries
                    .iter_mut()
                    .find(|old| same_coordinate(old, &item.entry))
                {
                    if old.pub_id != item.entry.pub_id && item.item.replace && item.item.delete_old
                    {
                        superseded.push(old.clone());
                    }
                    *old = item.entry.clone();
                } else {
                    entries.push(item.entry.clone());
                }
            }
            Ok(())
        },
    )
    .map_err(|error| match error {
        error @ SpotPublishError::SentNotIndexed { .. } => error,
        error => SpotPublishError::SentNotIndexed {
            pub_id: "batch".into(),
            sent_part_msg_ids: sent,
            meta_msg_ids: Vec::new(),
            failed_step: "consolidate_batch_meta",
            reason: error.to_string(),
        },
    })?;
    outcome.meta_generation = mutation.meta_generation;
    outcome.meta_msg_id = mutation.meta_msg_ids.first().copied();
    for success in &mut outcome.succeeded {
        success.replaced_existing = !success.idempotent_noop
            && prepared.head.snapshot.entries.iter().any(|old| {
                old.group == success.group
                    && old.name == success.name
                    && old.version == success.version
            });
    }
    for &index in &uploaded {
        let pub_id = &prepared.items[index].entry.pub_id;
        let saved = (|| {
            let mut receipt = super::receipt::load_publish_receipt(
                storage,
                &account.account_id,
                &req.peer_id,
                pub_id,
            )?
            .ok_or_else(|| SpotPublishError::Io("batch receipt missing after commit".into()))?;
            receipt.meta_doc_sha256 = Some(mutation.meta_doc_sha256.clone());
            receipt.meta_msg_ids = mutation.meta_msg_ids.clone();
            receipt.indexed = true;
            super::receipt::save_publish_receipt(storage, &account.account_id, &receipt)
        })();
        if let Err(error) = saved {
            outcome.cleanup_errors.push(format!(
                "indexed publication {pub_id}: receipt update failed: {error}"
            ));
        }
    }
    // Destructive operations are never performed through the non-destructive batch scope.
    drop(scope);
    let (deleted, cleanup_errors) = super::batch_cleanup::cleanup(
        account,
        storage,
        key,
        req,
        &mutation,
        &superseded,
        transport,
        &mut pacer,
    );
    outcome.deleted_old_msg_ids = deleted;
    outcome.cleanup_errors.extend(cleanup_errors);
    Ok(outcome)
}

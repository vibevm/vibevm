//! Conservative cleanup: every live publication protects its physical message IDs.
use std::collections::BTreeSet;

use super::{batch_types::BatchPublishRequest, rebase::MetaMutationReport};
use crate::spot::{
    accounts::{PinnedAccount, SpotStorageLayout},
    pacing::{BunchPacer, TelegramBunchQueue},
    peers::resolve_head,
    transport::TelegramTransport,
    wire::{SpotMetaEntry, SpotProtection},
};

#[allow(clippy::too_many_arguments)]
pub(super) fn cleanup(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: &SpotProtection,
    req: &BatchPublishRequest,
    mutation: &MetaMutationReport,
    superseded: &[SpotMetaEntry],
    transport: &dyn TelegramTransport,
    pacer: &mut BunchPacer<'_>,
) -> (Vec<u64>, Vec<String>) {
    let mut deleted = Vec::new();
    let mut errors = Vec::new();
    if superseded.is_empty() {
        return (deleted, errors);
    }
    let result = (|| {
        let live = resolve_head(
            account,
            &req.peer_id,
            &req.repo_id,
            key,
            Some(storage),
            None,
            false,
            transport,
        )?;
        if live.doc_sha256 != mutation.meta_doc_sha256 {
            return Err(super::SpotPublishError::Io(
                "cleanup skipped: META changed after commit".into(),
            ));
        }
        let mut protected: BTreeSet<u64> = live.part_msg_ids.iter().copied().collect();
        for entry in &live.snapshot.entries {
            // Explicit locators are protected even when the publication fails verification.
            for locator in &entry.part_locators {
                if let Some(id) = locator.strip_prefix("msg:").and_then(|id| id.parse().ok()) {
                    protected.insert(id);
                }
            }
            protected.extend(super::verified_message_ids(
                account,
                &live.peer,
                &req.repo_id,
                key,
                entry,
                transport,
            )?);
        }
        let mut candidates = BTreeSet::new();
        for old in superseded {
            candidates.extend(super::verified_message_ids(
                account,
                &live.peer,
                &req.repo_id,
                key,
                old,
                transport,
            )?);
        }
        candidates.retain(|id| !protected.contains(id));
        // Consent can take time. Resolve the head again before each separately gated delete.
        let result = TelegramBunchQueue::new(candidates).process(
            pacer,
            true,
            |_| "Superseded message".into(),
            |id, _, pacer| {
                let current = resolve_head(
                    account,
                    &req.peer_id,
                    &req.repo_id,
                    key,
                    Some(storage),
                    None,
                    false,
                    transport,
                )?;
                if current.doc_sha256 != live.doc_sha256 || current.pointer != live.pointer {
                    return Err(super::SpotPublishError::Io(
                        "cleanup stopped: concurrent META head change".into(),
                    ));
                }
                let outcome = transport
                    .delete_messages(&account.session, &req.peer_id, &[id])
                    .inspect_err(|error| pacer.wait_after_error(error))?;
                deleted.extend(
                    outcome
                        .deleted
                        .into_iter()
                        .filter(|deleted_id| *deleted_id == id),
                );
                if !outcome.refused.is_empty() {
                    errors.push(format!(
                        "Telegram refused deletion of superseded message {id}"
                    ));
                }
                Ok::<(), super::SpotPublishError>(())
            },
        );
        if let Some((_, error)) = result.failed.into_iter().next() {
            return Err(error);
        }
        Ok::<(), super::SpotPublishError>(())
    })();
    if let Err(error) = result {
        errors.push(error.to_string());
    }
    (deleted, errors)
}

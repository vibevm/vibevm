//! Fresh-full-META rebase loop and bounded FLOOD_WAIT/TimeoutAfterWrite retry helpers
//! (`PROP-086#SPOT-PUBLISH`, `#SPOT-RECOVERY`).

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::peers::{SpotHeadPointer, VerifiedHead, resolve_head, splice_head_pointer};
use crate::spot::progress::{self, Phase};
use crate::spot::transport::{PeerId, TelegramError, TelegramTransport};
use crate::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotMetaEntry, SpotProtection,
    encode_document_parts,
};

use super::SpotPublishError;
use super::receipt::{random_id, reconcile_sent_parts};

const MAX_REBASE_ATTEMPTS: usize = 4;
const MAX_FLOOD_WAIT_RETRIES: usize = 3;

/// Result of a META-only mutation (e.g. removing an entry or updating description).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaMutationReport {
    pub meta_reused: bool,
    pub meta_generation: u64,
    pub meta_doc_sha256: String,
    pub meta_msg_ids: Vec<u64>,
    pub rebased_concurrent_head: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_meta_mutation_with_rebase<F>(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    peer_id: &PeerId,
    repo_id: &str,
    key: &SpotProtection,
    new_meta: bool,
    baseline_head: Option<&VerifiedHead>,
    subject_pub_id: &str,
    sent_part_msg_ids: &[u64],
    transport: &dyn TelegramTransport,
    mut mutator: F,
) -> Result<MetaMutationReport, SpotPublishError>
where
    F: FnMut(&mut Vec<SpotMetaEntry>) -> Result<(), SpotPublishError>,
{
    let baseline_gen = baseline_head.map(|h| h.snapshot.generation);
    let baseline_sha = baseline_head.map(|h| h.doc_sha256.as_str());
    let mut rebased = false;

    for attempt in 0..MAX_REBASE_ATTEMPTS {
        let fresh = resolve_head(
            account,
            peer_id,
            repo_id,
            key,
            Some(storage),
            None,
            false,
            transport,
        )?;
        if attempt > 0
            || baseline_gen.is_some_and(|g| fresh.snapshot.generation != g)
            || baseline_sha.is_some_and(|s| fresh.doc_sha256 != s)
        {
            rebased = true;
        }

        let mut next_snap = fresh.snapshot.clone();
        mutator(&mut next_snap.entries)?;
        next_snap.generation = fresh.snapshot.generation + 1;
        next_snap.predecessor_doc_sha256 = Some(fresh.doc_sha256.clone());

        let meta_bytes = next_snap.to_json_bytes()?;
        let meta_pub_id = random_id("meta")?;
        let (meta_pngs, meta_doc_sha) = if key.is_raw() {
            let (b, h) = crate::spot::wire::encode_raw_meta(&next_snap)?;
            (vec![b], h)
        } else {
            encode_document_parts(
                &EncodeOptions {
                    repo_id: repo_id.to_string(),
                    pub_id: meta_pub_id.clone(),
                    kind: SpotDocumentKind::Meta,
                    max_chunk_plaintext: 1024 * 1024,
                    cover: CoverSpec::Meta,
                },
                key,
                &meta_bytes,
            )?
        };

        let index_name = |idx, reuse| {
            if key.is_raw() {
                crate::spot::wire::raw::META_NAME.into()
            } else if reuse {
                format!("meta-gen-{}.png", next_snap.generation)
            } else {
                format!("meta-gen-{}-part-{idx}.png", next_snap.generation)
            }
        };
        let update = |idx, reuse| {
            progress::emit(Phase::UpdateIndex {
                filename: index_name(idx, reuse),
                generation: next_snap.generation,
                reuse,
            })
        };
        let mut meta_msg_ids = Vec::with_capacity(meta_pngs.len());
        // Telegram cannot atomically change a document and its about pointer. Acquire consent
        // for both writes first. A crash between them leaves a digest mismatch until recover.
        let eligible = fresh.pointer.msg_id.filter(|_| {
            !new_meta
                && !fresh.peer.kind.uses_per_account_message_ids()
                && fresh.pointer.part_count == 1
                && meta_pngs.len() == 1
        });
        let mut reused = false;
        let mut scope = None;
        if let Some(id) = eligible {
            transport.acquire_meta_scope(&account.session, peer_id)?;
            scope = Some(MetaScope(transport));
            let latest = resolve_head(
                account,
                peer_id,
                repo_id,
                key,
                Some(storage),
                None,
                false,
                transport,
            )?;
            if latest.pointer != fresh.pointer || latest.doc_sha256 != fresh.doc_sha256 {
                rebased = true;
                continue;
            }
            let (filename, mime) = if key.is_raw() {
                (
                    crate::spot::wire::raw::META_NAME.to_owned(),
                    "application/json",
                )
            } else {
                (
                    format!("meta-gen-{}.png", next_snap.generation),
                    "image/png",
                )
            };
            update(0, true);
            match transport.edit_message_document(
                &account.session,
                peer_id,
                id,
                &filename,
                mime,
                &meta_pngs[0],
                crate::spot::wire::META_CAPTION,
            ) {
                Ok(msg) if msg.local_msg_id == id => {
                    meta_msg_ids.push(id);
                    reused = true
                }
                Ok(_) => return Err(recovery()),
                Err(TelegramError::NotFound | TelegramError::PermissionDenied { .. }) => {}
                Err(TelegramError::Internal(ref msg))
                    if msg == "edit_message_document unsupported"
                        || [
                            "MESSAGE_EDIT_TIME_EXPIRED",
                            "MESSAGE_ID_INVALID",
                            "MESSAGE_NOT_MODIFIED",
                            "MESSAGE_AUTHOR_REQUIRED",
                        ]
                        .iter()
                        .any(|code| {
                            msg.split(|c: char| !c.is_ascii_uppercase() && c != '_')
                                .any(|word| word == *code)
                        }) => {}
                Err(TelegramError::TimeoutAfterWrite | TelegramError::Disconnected) => {
                    return Err(recovery());
                }
                Err(e) => return Err(e.into()),
            }
        }
        let _scope = scope;
        if !reused {
            for (idx, png) in meta_pngs.iter().enumerate() {
                update(idx, false);
                let result = if key.is_raw() {
                    transport
                        .send_document(
                            &account.session,
                            peer_id,
                            crate::spot::wire::raw::META_NAME,
                            "application/json",
                            png,
                            crate::spot::wire::META_CAPTION,
                        )
                        .map(|m| m.local_msg_id)
                        .map_err(SpotPublishError::from)
                } else {
                    send_document_with_reconcile(
                        account,
                        peer_id,
                        repo_id,
                        &meta_pub_id,
                        SpotDocumentKind::Meta,
                        idx as u16,
                        &format!("meta-gen-{}-part-{idx}.png", next_snap.generation),
                        png,
                        crate::spot::wire::META_CAPTION,
                        &[],
                        transport,
                    )
                };
                match result {
                    Ok(mid) => meta_msg_ids.push(mid),
                    Err(err) => {
                        return Err(SpotPublishError::SentNotIndexed {
                            pub_id: subject_pub_id.to_string(),
                            sent_part_msg_ids: sent_part_msg_ids.to_vec(),
                            meta_msg_ids,
                            failed_step: "publish_meta",
                            reason: err.to_string(),
                        });
                    }
                }
            }
        }
        // Re-check current head right before moving the `about` pointer to detect racing writers!
        let peer = if reused {
            let current = transport
                .get_peer_info(&account.session, peer_id)
                .map_err(|_| recovery())?;
            if current.about != fresh.peer.about {
                return Err(recovery());
            }
            current
        } else {
            let pre_edit = resolve_head(
                account,
                peer_id,
                repo_id,
                key,
                Some(storage),
                None,
                false,
                transport,
            )?;
            if pre_edit.doc_sha256 != fresh.doc_sha256 {
                rebased = true;
                continue;
            }

            pre_edit.peer
        };
        let pointer = SpotHeadPointer::for_peer(
            &peer,
            &meta_pub_id,
            &meta_doc_sha,
            meta_msg_ids.len() as u16,
            meta_msg_ids.first().copied(),
        );
        let updated_about =
            splice_head_pointer(&peer.about, &pointer, peer.about_limit).map_err(|e| {
                if reused {
                    recovery()
                } else {
                    SpotPublishError::Io(e.to_string())
                }
            })?;

        match edit_about_with_retry(account, peer_id, &updated_about, transport) {
            Err(_) if reused => return Err(recovery()),
            Ok(()) | Err(TelegramError::TimeoutAfterWrite) => {}
            Err(err) => {
                return Err(SpotPublishError::SentNotIndexed {
                    pub_id: subject_pub_id.to_string(),
                    sent_part_msg_ids: sent_part_msg_ids.to_vec(),
                    meta_msg_ids,
                    failed_step: "edit_peer_about",
                    reason: err.to_string(),
                });
            }
        }

        // Read back observed head: only the head Telegram actually holds indexes this mutation!
        progress::emit(Phase::VerifyIndex(index_name(0, reused)));
        let post_edit = resolve_head(
            account,
            peer_id,
            repo_id,
            key,
            Some(storage),
            None,
            false,
            transport,
        )
        .map_err(|e| if reused { recovery() } else { e.into() })?;
        if post_edit.doc_sha256 == meta_doc_sha {
            return Ok(MetaMutationReport {
                meta_reused: reused,
                meta_generation: next_snap.generation,
                meta_doc_sha256: meta_doc_sha,
                meta_msg_ids,
                rebased_concurrent_head: rebased,
            });
        }
        if reused {
            return Err(recovery());
        }
        // Another writer moved `about` concurrently — rebase onto the newly observed full META.
        rebased = true;
    }

    Err(SpotPublishError::SentNotIndexed {
        pub_id: subject_pub_id.to_string(),
        sent_part_msg_ids: sent_part_msg_ids.to_vec(),
        meta_msg_ids: Vec::new(),
        failed_step: "rebase_head",
        reason: "concurrent writers kept advancing head after bounded rebase attempts".into(),
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn send_document_with_reconcile(
    account: &PinnedAccount,
    peer_id: &PeerId,
    repo_id: &str,
    pub_id: &str,
    kind: SpotDocumentKind,
    part_index: u16,
    filename: &str,
    png: &[u8],
    caption: &str,
    entities: &[crate::spot::markdown::TelegramEntity],
    transport: &dyn TelegramTransport,
) -> Result<u64, SpotPublishError> {
    for _ in 0..=MAX_FLOOD_WAIT_RETRIES {
        match transport.send_document_formatted(
            &account.session,
            peer_id,
            filename,
            "image/png",
            png,
            caption,
            entities,
        ) {
            Ok(mref) => return Ok(mref.local_msg_id),
            Err(TelegramError::FloodWait { .. }) => continue,
            Err(TelegramError::TimeoutAfterWrite) => {
                let rec = reconcile_sent_parts(account, peer_id, repo_id, pub_id, kind, transport)?;
                if let Some(&mid) = rec.get(&part_index) {
                    return Ok(mid);
                }
                return Err(SpotPublishError::Transport(
                    TelegramError::TimeoutAfterWrite,
                ));
            }
            Err(other) => return Err(SpotPublishError::Transport(other)),
        }
    }
    Err(SpotPublishError::Transport(TelegramError::FloodWait {
        seconds: 1,
    }))
}

fn edit_about_with_retry(
    account: &PinnedAccount,
    peer_id: &PeerId,
    new_about: &str,
    transport: &dyn TelegramTransport,
) -> Result<(), TelegramError> {
    for _ in 0..=MAX_FLOOD_WAIT_RETRIES {
        match transport.edit_peer_about(&account.session, peer_id, new_about) {
            Ok(()) => return Ok(()),
            Err(TelegramError::FloodWait { .. }) => continue,
            Err(other) => return Err(other),
        }
    }
    Err(TelegramError::FloodWait { seconds: 1 })
}

struct MetaScope<'a>(&'a dyn TelegramTransport);
impl Drop for MetaScope<'_> {
    fn drop(&mut self) {
        self.0.release_meta_scope();
    }
}
fn recovery() -> SpotPublishError {
    SpotPublishError::Io("META may have changed before the head pointer was verified; run `vibe registry spot recover <repo>` before retrying".into())
}

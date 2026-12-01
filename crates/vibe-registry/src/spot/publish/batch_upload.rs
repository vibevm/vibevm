//! Upload precomputed batch payloads and verify their complete readback.
use std::{collections::BTreeMap, time::Duration};

use super::{SpotPublishError, batch_prepare::PreparedItem, batch_types::BatchPublishRequest};
use crate::spot::{
    accounts::{PinnedAccount, SpotStorageLayout},
    peers::VerifiedHead,
    progress::{self, Phase},
    transport::{TelegramError, TelegramTransport, flood::retry_flood_wait},
    wire::{self, SpotDocumentKind, SpotProtection},
};

#[allow(clippy::too_many_arguments)]
pub(super) fn upload(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: &SpotProtection,
    req: &BatchPublishRequest,
    head: &VerifiedHead,
    prepared: &mut PreparedItem,
    sent: &mut Vec<u64>,
    transport: &dyn TelegramTransport,
    sleep: &mut impl FnMut(Duration),
    target: Option<&progress::RepoContext>,
) -> Result<(), SpotPublishError> {
    let mut receipt = super::receipt::PublishReceipt {
        raw: key.is_raw(),
        zip: prepared.item.zip,
        plain: matches!(key, SpotProtection::Plain),
        op_id: prepared.entry.pub_id.clone(),
        repo_id: req.repo_id.clone(),
        peer_id: req.peer_id.clone(),
        pub_id: prepared.entry.pub_id.clone(),
        group: prepared.entry.group.clone(),
        name: prepared.entry.name.clone(),
        version: prepared.entry.version.clone(),
        content_sha256: prepared.entry.content_sha256.clone(),
        doc_sha256: prepared.entry.doc_sha256.clone(),
        part_count: prepared.entry.part_count,
        uploaded_parts: BTreeMap::new(),
        meta_pub_id: None,
        meta_doc_sha256: None,
        meta_msg_ids: Vec::new(),
        indexed: false,
    };
    super::receipt::save_publish_receipt(storage, &account.account_id, &receipt)?;
    for (index, bytes) in prepared.parts.iter().enumerate() {
        let filename = &prepared.filenames[index];
        progress::emit(Phase::UploadPackage {
            bytes: Some(bytes.len() as u64),
            filename: progress::safe_basename(filename.as_ref()),
            chat: target.and_then(|t| t.chat.clone()),
            part: index as u64 + 1,
            total: prepared.parts.len() as u64,
        });
        let header = format!(
            "{}/{}@{}",
            prepared.entry.group, prepared.entry.name, prepared.entry.version
        );
        let caption = if index == 0 {
            &prepared.caption
        } else {
            &header
        };
        let entities = if index == 0 {
            prepared.entities.as_slice()
        } else {
            &[]
        };
        let mime = if !key.is_raw() {
            "image/png"
        } else if prepared.item.zip {
            "application/zip"
        } else {
            "application/gzip"
        };
        let sent_result = retry_flood_wait(
            || {
                if key.is_raw() {
                    transport.send_document_with_thumb(
                        &account.session,
                        &req.peer_id,
                        filename,
                        mime,
                        bytes,
                        caption,
                        entities,
                        prepared.thumbnail.as_deref(),
                    )
                } else {
                    transport.send_document_formatted(
                        &account.session,
                        &req.peer_id,
                        filename,
                        mime,
                        bytes,
                        caption,
                        entities,
                    )
                }
            },
            &mut *sleep,
        );
        let mid = match sent_result {
            Ok(message) => message.local_msg_id,
            Err(TelegramError::TimeoutAfterWrite) if !key.is_raw() => {
                let reconciled = super::receipt::reconcile_sent_parts(
                    account,
                    &req.peer_id,
                    &req.repo_id,
                    &prepared.entry.pub_id,
                    SpotDocumentKind::Package,
                    transport,
                )?;
                *reconciled
                    .get(&(index as u16))
                    .ok_or(TelegramError::TimeoutAfterWrite)?
            }
            Err(error) => return Err(error.into()),
        };
        sent.push(mid);
        receipt.uploaded_parts.insert(index as u16, mid);
        super::receipt::save_publish_receipt(storage, &account.account_id, &receipt)?;
    }
    prepared.entry.part_locators = sent
        .iter()
        .enumerate()
        .map(|(index, id)| {
            if head.peer.kind.uses_per_account_message_ids() {
                format!("pub:{}:part:{index}", prepared.entry.pub_id)
            } else {
                format!("msg:{id}")
            }
        })
        .collect();
    if key.is_raw() {
        let mid = sent
            .first()
            .ok_or_else(|| SpotPublishError::Io("missing uploaded archive".into()))?;
        let doc = transport
            .get_message_by_id(&account.session, &req.peer_id, *mid)?
            .and_then(|message| message.document)
            .ok_or_else(|| SpotPublishError::Io("missing uploaded archive".into()))?;
        let bytes = transport.download_document_limited(
            &account.session,
            &req.peer_id,
            &doc.doc_id,
            wire::MAX_ENCRYPTED_TOTAL_BYTES,
        )?;
        wire::extract_and_verify_raw_archive(
            &bytes,
            &prepared.entry.doc_sha256,
            &prepared.entry.content_sha256,
            &prepared.entry.group,
            &prepared.entry.name,
            &prepared.entry.version,
        )?;
    } else {
        let (parts, _) = crate::spot::peers::fetch_publication_parts(
            account,
            &head.peer,
            &req.repo_id,
            &prepared.entry.pub_id,
            prepared.entry.part_count,
            &prepared.entry.part_locators,
            transport,
        )?;
        let slices: Vec<_> = parts.iter().map(Vec::as_slice).collect();
        let decoded = wire::decode_document_parts(
            &slices,
            key,
            Some(&req.repo_id),
            Some(&prepared.entry.pub_id),
            Some(SpotDocumentKind::Package),
        )?;
        if decoded.doc_sha256 != prepared.entry.doc_sha256 {
            return Err(crate::spot::peers::SpotPeerError::HeadDigestMismatch.into());
        }
        wire::extract_verified_package(
            &decoded.plaintext,
            Some(&prepared.entry.group),
            Some(&prepared.entry.name),
            Some(&prepared.entry.version),
            Some(&prepared.entry.content_sha256),
        )?;
    }
    Ok(())
}

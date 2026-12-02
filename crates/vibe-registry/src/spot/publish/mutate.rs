//! Package publication and META entry mutations using secret-free receipts
//! and fresh-full-META rebasing (`PROP-086#SPOT-RIGHTS`, `#SPOT-PUBLISH`,
//! `#SPOT-RECOVERY`, `PROP-088#UI-PACKAGE`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");

use crate::spot::progress::{self, Phase};
use std::collections::BTreeMap;

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::peers::{fetch_publication_parts, resolve_head};
use crate::spot::transport::{PeerId, TelegramTransport};
use crate::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotEntryKind, SpotMetaEntry, SpotProtection,
    decode_document_parts, encode_document_parts, extract_verified_package,
};

use super::SpotPublishError;
use super::rebase::{
    MetaMutationReport, apply_meta_mutation_with_rebase, send_document_with_reconcile,
};
use super::receipt::{
    PublishReceipt, load_publish_receipt, random_id, reconcile_sent_parts, save_publish_receipt,
};

pub use super::types::{PublishOutcome, PublishPackageRequest};

/// Publish a package directory to a Spot peer using strict ordering:
/// upload PNG parts -> verify parts -> read latest full META -> publish new META ->
/// update ONLY the `about` head pointer -> verify read-back (rebasing disjoint concurrent writes).
pub fn publish_package(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &PublishPackageRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PublishOutcome, SpotPublishError> {
    publish_package_formatted(account, storage, key, req, None, offline, transport)
}
/// Publish release notes whose entity coordinates are relative to the description (without the coordinate header).
pub fn publish_package_formatted(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &PublishPackageRequest,
    entities: Option<&[crate::spot::markdown::TelegramEntity]>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PublishOutcome, SpotPublishError> {
    publish_with_repo_label(
        account, storage, key, req, entities, offline, transport, None,
    )
}
/// Publish with the configured, local repository alias for human progress.
#[allow(clippy::too_many_arguments)]
pub fn publish_with_repo_label(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: impl Into<SpotProtection>,
    req: &PublishPackageRequest,
    entities: Option<&[crate::spot::markdown::TelegramEntity]>,
    offline: bool,
    transport: &dyn TelegramTransport,
    target: Option<&progress::RepoContext>,
) -> Result<PublishOutcome, SpotPublishError> {
    let key = key.into();
    let filename = req
        .filename
        .as_deref()
        .map(crate::spot::wire::validate_spot_filename)
        .transpose()?;
    if offline {
        return Err(SpotPublishError::OfflineWriteForbidden);
    }
    if req.zip && !key.is_raw() {
        return Err(SpotPublishError::Io("--zip requires raw archives".into()));
    }
    let mut completed_steps = Vec::new();

    // Pack & verify in private staging before any network call.
    let (archive_bytes, content_sha256) =
        crate::spot::wire::pack_for_publication(&req.package_dir)?;
    let stage = extract_verified_package(&archive_bytes, None, None, None, Some(&content_sha256))?;
    let group = stage.group().to_string();
    let name = stage.name().to_string();
    let version = stage.version().to_string();

    let header = format!("{group}/{name}@{version}");
    let rich = entities.is_some();
    let (caption, entities) = package_caption(&header, req.description.as_deref(), entities)?;
    let mut thumb = None;
    let cover = match &req.custom_cover_png {
        Some(path) => {
            progress::emit(Phase::PrepareImage(progress::safe_basename(path)));
            let data = crate::spot::wire::read_cover_image(path)?;
            if key.is_raw() {
                thumb = Some(crate::spot::wire::make_telegram_thumbnail_jpeg(&data)?);
                CoverSpec::Meta
            } else {
                CoverSpec::CustomPng(crate::spot::wire::normalize_cover_to_png(&data)?)
            }
        }
        None => CoverSpec::Package {
            name: format!("{group}/{name}"),
            version: version.clone(),
        },
    };
    completed_steps.push("packed_and_verified_archive".into());

    // Step 1: Read current verified head to check idempotency / coordinate conflict.
    if let Some(t) = target {
        t.read_index();
    }
    let initial_head = resolve_head(
        account,
        &req.peer_id,
        &req.repo_id,
        &key,
        Some(storage),
        None,
        false,
        transport,
    )?;
    if let Some(existing) = initial_head
        .snapshot
        .entries
        .iter()
        .find(|e| e.group == group && e.name == name && e.version == version)
    {
        if existing.content_sha256 != content_sha256 && !req.replace {
            return Err(SpotPublishError::CoordinateContentConflict {
                group,
                name,
                version,
            });
        }
        if existing.content_sha256 == content_sha256
            && !req.presentation_only_update
            && (existing.kind == SpotEntryKind::Redirect) == req.torrent.is_some()
        {
            return Ok(PublishOutcome {
                pub_id: existing.pub_id.clone(),
                group,
                name,
                version,
                content_sha256,
                doc_sha256: existing.doc_sha256.clone(),
                part_msg_ids: Vec::new(),
                meta_generation: initial_head.snapshot.generation,
                meta_doc_sha256: initial_head.doc_sha256,
                rebased_concurrent_head: false,
                meta_reused: false,
                meta_msg_id: initial_head.pointer.msg_id,
                replaced_existing: false,
                deleted_old_msg_ids: Vec::new(),
                old_delete_error: None,
                idempotent_noop: true,
                completed_steps,
            });
        }
    }

    // Step 2: Load or create secret-free receipt; upload missing PNG parts without duplicates.
    let op_id = match &req.op_id {
        Some(id) => id.clone(),
        None => random_id("pub")?,
    };
    let mut receipt =
        match load_publish_receipt(storage, &account.account_id, &req.peer_id, &op_id)? {
            Some(existing)
                if existing.torrent != req.torrent.is_some()
                    || existing.raw != key.is_raw()
                    || existing.zip != req.zip
                    || existing.plain != matches!(key, SpotProtection::Plain) =>
            {
                return Err(SpotPublishError::Io(
                    "publication receipt protection differs from enrollment".into(),
                ));
            }
            Some(existing) if existing.content_sha256 == content_sha256 => existing,
            _ => {
                let pub_id = random_id("pkg")?;
                PublishReceipt {
                    torrent: req.torrent.is_some(),
                    raw: key.is_raw(),
                    zip: req.zip,
                    plain: matches!(key, SpotProtection::Plain),
                    op_id: op_id.clone(),
                    repo_id: req.repo_id.clone(),
                    peer_id: req.peer_id.clone(),
                    pub_id,
                    group: group.clone(),
                    name: name.clone(),
                    version: version.clone(),
                    content_sha256: content_sha256.clone(),
                    doc_sha256: String::new(),
                    part_count: 0,
                    uploaded_parts: BTreeMap::new(),
                    meta_pub_id: None,
                    meta_doc_sha256: None,
                    meta_msg_ids: Vec::new(),
                    indexed: false,
                }
            }
        };

    let document_kind = if req.torrent.is_some() {
        SpotDocumentKind::Redirect
    } else {
        SpotDocumentKind::Package
    };
    // Reconcile any parts Telegram already applied before a previous timeout!
    if !key.is_raw() {
        let reconciled = reconcile_sent_parts(
            account,
            &req.peer_id,
            &req.repo_id,
            &receipt.pub_id,
            document_kind,
            transport,
        )?;
        for (idx, mid) in reconciled {
            receipt.uploaded_parts.entry(idx).or_insert(mid);
        }
    }
    let max_chunk = req.max_chunk_plaintext.max(1024);
    if receipt.part_count > 0
        && receipt.uploaded_parts.len() == usize::from(receipt.part_count)
        && !receipt.doc_sha256.is_empty()
    {
        completed_steps.push("reconciled_existing_parts".into());
    } else {
        let (pngs, doc_sha) = if req.torrent.is_some() {
            super::torrent_publish::prepare(
                req,
                &receipt,
                &key,
                &archive_bytes,
                stage.root(),
                cover,
            )?
        } else if key.is_raw() {
            let bytes = if req.zip {
                crate::spot::wire::pack_package_dir_zip(stage.root())?.0
            } else {
                archive_bytes
            };
            let sha = crate::spot::wire::raw::digest(&bytes);
            (vec![bytes], sha)
        } else {
            encode_document_parts(
                &EncodeOptions {
                    repo_id: req.repo_id.clone(),
                    pub_id: receipt.pub_id.clone(),
                    kind: SpotDocumentKind::Package,
                    max_chunk_plaintext: max_chunk,
                    cover,
                },
                &key,
                &archive_bytes,
            )?
        };
        receipt.part_count = pngs.len() as u16;
        if receipt.doc_sha256.is_empty() {
            receipt.doc_sha256 = doc_sha;
        }
        save_publish_receipt(storage, &account.account_id, &receipt)?;

        for (idx, png) in pngs.iter().enumerate() {
            let part_idx = idx as u16;
            if receipt.uploaded_parts.contains_key(&part_idx) {
                continue;
            }
            let (ext, mime) = if req.torrent.is_some() {
                ("torrent", "application/x-bittorrent")
            } else if req.zip {
                ("zip", "application/zip")
            } else {
                ("tar.gz", "application/gzip")
            };
            let name_on_post = if key.is_raw() && req.torrent.is_some() {
                format!("{name}-{version}.torrent")
            } else if key.is_raw() {
                filename
                    .clone()
                    .unwrap_or_else(|| format!("{name}-{version}.{ext}"))
            } else {
                filename
                    .as_ref()
                    .map(|f| crate::spot::wire::part_filename(f, idx, pngs.len()))
                    .unwrap_or_else(|| format!("{name}-{version}-part-{idx}.png"))
            };
            progress::emit(Phase::UploadPackage {
                bytes: Some(png.len() as u64),
                filename: progress::safe_basename(name_on_post.as_ref()),
                chat: target.and_then(|t| t.chat.clone()),
                part: idx as u64 + 1,
                total: pngs.len() as u64,
            });
            let mid = if key.is_raw() {
                transport
                    .send_document_with_thumb(
                        &account.session,
                        &req.peer_id,
                        &name_on_post,
                        mime,
                        png,
                        &caption,
                        &entities,
                        thumb.as_deref(),
                    )?
                    .local_msg_id
            } else {
                send_document_with_reconcile(
                    account,
                    &req.peer_id,
                    &req.repo_id,
                    &receipt.pub_id,
                    document_kind,
                    part_idx,
                    &name_on_post,
                    png,
                    if idx == 0 || req.description.is_some() && entities.is_empty() && !rich {
                        &caption
                    } else {
                        &header
                    },
                    if idx == 0 { &entities } else { &[] },
                    transport,
                )?
            };
            receipt.uploaded_parts.insert(part_idx, mid);
            save_publish_receipt(storage, &account.account_id, &receipt)?;
        }
        completed_steps.push("uploaded_package_parts".into());
    }

    let part_msg_ids: Vec<u64> = receipt.uploaded_parts.values().copied().collect();
    let part_locators: Vec<String> = (0..receipt.part_count)
        .map(|idx| {
            if initial_head.peer.kind.uses_per_account_message_ids() {
                format!("pub:{}:part:{idx}", receipt.pub_id)
            } else if let Some(mid) = receipt.uploaded_parts.get(&idx) {
                format!("msg:{mid}")
            } else {
                format!("pub:{}:part:{idx}", receipt.pub_id)
            }
        })
        .collect();

    // Verify uploaded parts read back cleanly & compute exact authoritative doc_sha256.
    let pkg_doc_sha = if key.is_raw() {
        let mid = part_msg_ids
            .first()
            .ok_or(SpotPublishError::Io("missing raw package message".into()))?;
        let d = transport
            .get_message_by_id(&account.session, &req.peer_id, *mid)?
            .and_then(|m| m.document)
            .ok_or(SpotPublishError::Io("missing uploaded archive".into()))?;
        let b = transport.download_document_limited(
            &account.session,
            &req.peer_id,
            &d.doc_id,
            crate::spot::wire::MAX_ENCRYPTED_TOTAL_BYTES,
        )?;
        if req.torrent.is_some() {
            super::torrent_publish::verify_raw_carrier(&b, &receipt.doc_sha256)?;
        } else {
            crate::spot::wire::extract_and_verify_raw_archive(
                &b,
                &receipt.doc_sha256,
                &content_sha256,
                &group,
                &name,
                &version,
            )?;
        }
        receipt.doc_sha256.clone()
    } else {
        let (readback_pngs, _) = fetch_publication_parts(
            account,
            &initial_head.peer,
            &req.repo_id,
            &receipt.pub_id,
            receipt.part_count,
            &part_locators,
            transport,
        )?;
        let rb_slices: Vec<&[u8]> = readback_pngs.iter().map(Vec::as_slice).collect();
        let decoded_rb = decode_document_parts(
            &rb_slices,
            &key,
            Some(&req.repo_id),
            Some(&receipt.pub_id),
            Some(document_kind),
        )?;
        if decoded_rb.doc_sha256 != receipt.doc_sha256 {
            return Err(SpotPublishError::Io(
                "uploaded document digest mismatch".into(),
            ));
        }
        decoded_rb.doc_sha256
    };
    receipt.doc_sha256 = pkg_doc_sha.clone();
    save_publish_receipt(storage, &account.account_id, &receipt)?;
    completed_steps.push("verified_uploaded_parts".into());

    let new_entry = SpotMetaEntry {
        group: group.clone(),
        name: name.clone(),
        version: version.clone(),
        pub_id: receipt.pub_id.clone(),
        kind: if req.torrent.is_some() {
            SpotEntryKind::Redirect
        } else {
            SpotEntryKind::Package
        },
        content_sha256: content_sha256.clone(),
        doc_sha256: pkg_doc_sha.clone(),
        part_count: receipt.part_count,
        part_locators,
        description: req.description.clone(),
    };

    // Step 3: Commit mutation onto fresh full META with divergence rebase loop.
    let mut superseded = None;
    let mutation = apply_meta_mutation_with_rebase(
        account,
        storage,
        &req.peer_id,
        &req.repo_id,
        &key,
        req.new_meta,
        Some(&initial_head),
        &receipt.pub_id,
        &part_msg_ids,
        transport,
        |entries| {
            superseded = None;
            if let Some(pos) = entries.iter().position(|e| {
                e.group == new_entry.group
                    && e.name == new_entry.name
                    && e.version == new_entry.version
            }) {
                if entries[pos].content_sha256 != new_entry.content_sha256 {
                    if !req.replace {
                        return Err(SpotPublishError::HeadDivergedConflict {
                            group: new_entry.group.clone(),
                            name: new_entry.name.clone(),
                            version: new_entry.version.clone(),
                        });
                    }
                    superseded = Some(entries[pos].clone());
                }
                entries[pos] = new_entry.clone();
            } else {
                entries.push(new_entry.clone());
            }
            Ok(())
        },
    )?;

    receipt.meta_doc_sha256 = Some(mutation.meta_doc_sha256.clone());
    let meta_msg_id = mutation.meta_msg_ids.first().copied();
    receipt.meta_msg_ids = mutation.meta_msg_ids;
    receipt.indexed = true;
    save_publish_receipt(storage, &account.account_id, &receipt)?;
    completed_steps.push("indexed_in_head".into());

    let (deleted_old_msg_ids, old_delete_error) = match superseded.as_ref() {
        Some(old) if req.delete_old => super::replace::clean_old(
            account,
            &initial_head.peer,
            &req.repo_id,
            &key,
            old,
            &part_msg_ids,
            &receipt.meta_msg_ids,
            transport,
        ),
        _ => (vec![], None),
    };
    Ok(PublishOutcome {
        replaced_existing: superseded.is_some(),
        deleted_old_msg_ids,
        old_delete_error,
        pub_id: receipt.pub_id,
        group,
        name,
        version,
        content_sha256,
        doc_sha256: pkg_doc_sha,
        part_msg_ids,
        meta_generation: mutation.meta_generation,
        meta_doc_sha256: mutation.meta_doc_sha256,
        rebased_concurrent_head: mutation.rebased_concurrent_head,
        meta_reused: mutation.meta_reused,
        meta_msg_id,
        idempotent_noop: false,
        completed_steps,
    })
}

/// Remove one exact `(group, name, version)` row from a fresh full META snapshot,
/// preserving all other packages (including packages outside the manager's `depth` window).
/// Does NOT delete any physical Telegram messages.
#[allow(clippy::too_many_arguments)]
pub fn mutate_meta_remove_entry(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    peer_id: &PeerId,
    repo_id: &str,
    key: impl Into<SpotProtection>,
    group: &str,
    name: &str,
    version: &str,
    new_meta: bool,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<MetaMutationReport, SpotPublishError> {
    let key = key.into();
    if offline {
        return Err(SpotPublishError::OfflineWriteForbidden);
    }
    apply_meta_mutation_with_rebase(
        account,
        storage,
        peer_id,
        repo_id,
        &key,
        new_meta,
        None,
        "meta-remove",
        &[],
        transport,
        |entries| {
            let before = entries.len();
            entries.retain(|e| !(e.group == group && e.name == name && e.version == version));
            if entries.len() == before {
                return Err(SpotPublishError::EntryNotFound {
                    group: group.to_string(),
                    name: name.to_string(),
                    version: version.to_string(),
                });
            }
            Ok(())
        },
    )
}

/// Update ONLY the description metadata of an existing entry in a fresh full META snapshot
/// without changing its `content_sha256` or package payload.
#[allow(clippy::too_many_arguments)]
pub fn mutate_meta_update_description(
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
) -> Result<MetaMutationReport, SpotPublishError> {
    let key = key.into();
    if offline {
        return Err(SpotPublishError::OfflineWriteForbidden);
    }
    apply_meta_mutation_with_rebase(
        account,
        storage,
        peer_id,
        repo_id,
        &key,
        new_meta,
        None,
        "meta-update-desc",
        &[],
        transport,
        |entries| {
            let Some(slot) = entries
                .iter_mut()
                .find(|e| e.group == group && e.name == name && e.version == version)
            else {
                return Err(SpotPublishError::EntryNotFound {
                    group: group.to_string(),
                    name: name.to_string(),
                    version: version.to_string(),
                });
            };
            slot.description = new_description.clone();
            Ok(())
        },
    )
}

pub use super::caption::package_caption;

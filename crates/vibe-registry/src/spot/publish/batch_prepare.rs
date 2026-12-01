//! Immutable payload preparation: no Telegram writes, and no package rereads after consent.
use std::collections::BTreeSet;

use super::{SpotPublishError, batch_types::*};
use crate::spot::{
    accounts::{PinnedAccount, SpotStorageLayout},
    peers::{VerifiedHead, resolve_head},
    progress::{self, Phase},
    transport::TelegramTransport,
    wire::{
        self, CoverSpec, EncodeOptions, SpotDocumentKind, SpotEntryKind, SpotMetaEntry,
        SpotProtection,
    },
};

pub(super) struct PreparedItem {
    pub item: BatchPublishItem,
    pub entry: SpotMetaEntry,
    pub parts: Vec<Vec<u8>>,
    pub filenames: Vec<String>,
    pub caption: String,
    pub entities: Vec<crate::spot::markdown::TelegramEntity>,
    pub thumbnail: Option<Vec<u8>>,
    pub noop: bool,
}

pub(super) struct PreparedBatch {
    pub head: VerifiedHead,
    pub items: Vec<PreparedItem>,
    pub writes: usize,
}

pub(super) fn prepare(
    account: &PinnedAccount,
    storage: &SpotStorageLayout,
    key: &SpotProtection,
    req: &BatchPublishRequest,
    transport: &dyn TelegramTransport,
) -> Result<PreparedBatch, SpotPublishError> {
    if req.items.is_empty() {
        return Err(SpotPublishError::Io(
            "batch must contain at least one package".into(),
        ));
    }
    let mut items = Vec::with_capacity(req.items.len());
    let mut seen = BTreeSet::new();
    for (index, item) in req.items.iter().enumerate() {
        let prepared = prepare_item(item, req, key)
            .map_err(|error| SpotPublishError::Io(format!("batch item {}: {error}", index + 1)))?;
        let e = &prepared.entry;
        if !seen.insert((e.group.clone(), e.name.clone(), e.version.clone())) {
            return Err(SpotPublishError::Io(format!(
                "duplicate batch coordinate {}/{}@{} (item {})",
                e.group,
                e.name,
                e.version,
                index + 1
            )));
        }
        items.push(prepared);
    }
    let head = resolve_head(
        account,
        &req.peer_id,
        &req.repo_id,
        key,
        Some(storage),
        None,
        false,
        transport,
    )?;
    if !head.peer.kind.is_supported_for_spot() {
        return Err(SpotPublishError::DirectDialogUnsupported);
    }
    let mut snapshot = head.snapshot.clone();
    let mut writes = 0usize;
    for prepared in &mut items {
        if head.peer.kind.uses_per_account_message_ids() {
            prepared.entry.part_locators = (0..prepared.parts.len())
                .map(|index| format!("pub:{}:part:{index}", prepared.entry.pub_id))
                .collect();
        }
        let e = &prepared.entry;
        if let Some(old) = snapshot
            .entries
            .iter_mut()
            .find(|old| same_coordinate(old, e))
        {
            if old.content_sha256 == e.content_sha256 {
                prepared.noop = true;
                prepared.entry = old.clone();
                prepared.parts.clear();
                continue;
            }
            if !prepared.item.replace {
                return Err(SpotPublishError::CoordinateContentConflict {
                    group: e.group.clone(),
                    name: e.name.clone(),
                    version: e.version.clone(),
                });
            }
            *old = e.clone();
        } else {
            snapshot.entries.push(e.clone());
        }
        writes = writes
            .checked_add(prepared.parts.len())
            .ok_or_else(|| SpotPublishError::Io("batch write count overflow".into()))?;
    }
    if writes > 0 {
        snapshot.generation = snapshot
            .generation
            .checked_add(1)
            .ok_or_else(|| SpotPublishError::Io("META generation exhausted".into()))?;
        snapshot.predecessor_doc_sha256 = Some(head.doc_sha256.clone());
        let meta_parts = if key.is_raw() {
            wire::encode_raw_meta(&snapshot)?;
            1
        } else {
            wire::encode_document_parts(
                &EncodeOptions {
                    repo_id: req.repo_id.clone(),
                    pub_id: super::random_id("meta-batch")?,
                    kind: SpotDocumentKind::Meta,
                    max_chunk_plaintext: 1024 * 1024,
                    cover: CoverSpec::Meta,
                },
                key,
                &snapshot.to_json_bytes()?,
            )?
            .0
            .len()
        };
        writes = writes
            .checked_add(meta_parts + 1)
            .ok_or_else(|| SpotPublishError::Io("batch write count overflow".into()))?;
        // Validate the about budget locally too, before any package is sent.
        let pointer = crate::spot::peers::SpotHeadPointer::for_peer(
            &head.peer,
            "meta_0000000000000000",
            &"0".repeat(64),
            meta_parts as u16,
            Some(u64::MAX),
        );
        crate::spot::peers::splice_head_pointer(&head.peer.about, &pointer, head.peer.about_limit)?;
    }
    Ok(PreparedBatch {
        head,
        items,
        writes,
    })
}

pub(super) fn same_coordinate(a: &SpotMetaEntry, b: &SpotMetaEntry) -> bool {
    a.group == b.group && a.name == b.name && a.version == b.version
}

fn prepare_item(
    item: &BatchPublishItem,
    req: &BatchPublishRequest,
    key: &SpotProtection,
) -> Result<PreparedItem, SpotPublishError> {
    if item.zip && !key.is_raw() {
        return Err(SpotPublishError::Io("--zip requires raw archives".into()));
    }
    let filename = item
        .filename
        .as_deref()
        .map(wire::validate_spot_filename)
        .transpose()?;
    let (archive, content_sha256) = wire::pack_for_publication(&item.package_dir)?;
    let stage = wire::extract_verified_package(&archive, None, None, None, Some(&content_sha256))?;
    let (group, name, version) = (
        stage.group().to_owned(),
        stage.name().to_owned(),
        stage.version().to_owned(),
    );
    let header = format!("{group}/{name}@{version}");
    let rich = (!item.entities.is_empty()).then_some(item.entities.as_slice());
    let (caption, entities) = super::package_caption(&header, item.description.as_deref(), rich)?;
    let mut thumbnail = None;
    let cover = match &item.custom_cover_png {
        Some(path) => {
            progress::emit(Phase::PrepareImage(progress::safe_basename(path)));
            let data = wire::read_cover_image(path)?;
            if key.is_raw() {
                thumbnail = Some(wire::make_telegram_thumbnail_jpeg(&data)?);
                CoverSpec::Meta
            } else {
                CoverSpec::CustomPng(wire::normalize_cover_to_png(&data)?)
            }
        }
        None => CoverSpec::Package {
            name: format!("{group}/{name}"),
            version: version.clone(),
        },
    };
    let pub_id = super::random_id("pkg")?;
    let (parts, doc_sha256) = if key.is_raw() {
        let bytes = if item.zip {
            wire::pack_package_dir_zip(stage.root())?.0
        } else {
            archive
        };
        let sha = wire::raw::digest(&bytes);
        (vec![bytes], sha)
    } else {
        wire::encode_document_parts(
            &EncodeOptions {
                repo_id: req.repo_id.clone(),
                pub_id: pub_id.clone(),
                kind: SpotDocumentKind::Package,
                max_chunk_plaintext: req.max_chunk_plaintext.max(1024),
                cover,
            },
            key,
            &archive,
        )?
    };
    let filenames = (0..parts.len())
        .map(|index| {
            let name = if key.is_raw() {
                filename.clone().unwrap_or_else(|| {
                    format!(
                        "{name}-{version}.{}",
                        if item.zip { "zip" } else { "tar.gz" }
                    )
                })
            } else {
                filename
                    .as_ref()
                    .map(|name| wire::part_filename(name, index, parts.len()))
                    .unwrap_or_else(|| format!("{name}-{version}-part-{index}.png"))
            };
            wire::validate_spot_filename(&name).map_err(SpotPublishError::from)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PreparedItem {
        item: item.clone(),
        entry: SpotMetaEntry {
            group,
            name,
            version,
            pub_id,
            kind: SpotEntryKind::Package,
            content_sha256,
            doc_sha256,
            part_count: parts.len() as u16,
            // Upper-bound channel locator width before actual server message IDs exist.
            part_locators: (0..parts.len())
                .map(|_| format!("msg:{}", u64::MAX))
                .collect(),
            description: item.description.clone(),
        },
        parts,
        filenames,
        caption,
        entities,
        thumbnail,
        noop: false,
    })
}

//! GC admits only previously committed posts with positive ownership evidence. Filenames,
//! captions, extensions, and the absence of a message ID from META are not such evidence.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-PACKAGE");
use super::super::{
    catalog::{HistoryScanStatus, SpotCatalogClient, SpotCatalogError, scan_history_window},
    pacing::{BunchPacer, PacingPolicy, TelegramBunchQueue, system_entropy},
    peers::VerifiedHead,
    progress::safe_basename,
    publish::{CreateRepoReceipt, PublishReceipt},
    transport::{PeerId, TelegramMessage, TelegramTransport},
    wire::{self, SpotDocumentKind, SpotEntryKind, SpotMetaSnapshot},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
type Error = SpotCatalogError;
fn refuse(s: &str) -> Error {
    Error::Io(s.into())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrphanKind {
    OldMeta,
    OrphanedPackage,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrphanPost {
    pub msg_id: u64,
    pub kind: OrphanKind,
    pub filename: String,
    pub size_bytes: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcPlan {
    pub meta_generation: u64,
    pub live_msg_count: usize,
    pub scanned_messages: usize,
    pub orphans: Vec<OrphanPost>,
    account_id: String,
    peer_id: PeerId,
    repo_id: String,
    head_sha: String,
    all_archives: bool,
}
struct ArchiveIdentity {
    group: String,
    name: String,
    version: String,
    content: String,
}
struct Evidence {
    archive: Option<ArchiveIdentity>,
    ids: Vec<u64>,
    hash: String,
    pub_id: Option<String>,
    kind: OrphanKind,
}
fn receipts<T: DeserializeOwned>(dir: &Path, prefix: &str) -> Result<Vec<T>, Error> {
    let mut result = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(result),
        Err(_) => return Err(refuse("cannot inspect local publication receipts")),
    };
    for entry in entries {
        let entry = entry.map_err(|_| refuse("cannot inspect receipt"))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(prefix)
            || !name.ends_with(".json")
            || !entry.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        if !entry.metadata().is_ok_and(|m| m.len() <= 1024 * 1024) {
            continue;
        }
        let bytes =
            fs::read(entry.path()).map_err(|_| refuse("cannot read publication receipt"))?;
        if let Ok(receipt) = serde_json::from_slice(&bytes) {
            result.push(receipt);
        }
    }
    Ok(result)
}
fn evidence(c: &SpotCatalogClient) -> Result<Vec<Evidence>, Error> {
    let mut out = Vec::new();
    let dir = |peer: &PeerId| c.storage.peer_cache_dir(&c.account.account_id, peer);
    for r in receipts::<CreateRepoReceipt>(&dir(&PeerId("_create_receipts".into()))?, "create_")? {
        if r.head_set
            && r.peer_id.as_ref() == Some(&c.peer.id)
            && r.repo_id == c.repo_id
            && r.raw == c.key.is_raw()
            && r.plain == c.key.is_plain()
            && let Some(hash) = r.initial_meta_doc_sha256
        {
            out.push(Evidence {
                archive: None,
                ids: r.initial_meta_msg_ids,
                hash,
                pub_id: r.initial_meta_pub_id,
                kind: OrphanKind::OldMeta,
            });
        }
    }
    for r in receipts::<PublishReceipt>(&dir(&c.peer.id)?, "publish_")? {
        if !r.indexed
            || r.repo_id != c.repo_id
            || r.peer_id != c.peer.id
            || r.raw != c.key.is_raw()
            || r.plain != c.key.is_plain()
        {
            continue;
        }
        if let Some(hash) = r.meta_doc_sha256 {
            out.push(Evidence {
                archive: None,
                ids: r.meta_msg_ids,
                hash,
                pub_id: r.meta_pub_id,
                kind: OrphanKind::OldMeta,
            });
        }
        if usize::from(r.part_count) == r.uploaded_parts.len() {
            out.push(Evidence {
                archive: Some(ArchiveIdentity {
                    group: r.group,
                    name: r.name,
                    version: r.version,
                    content: r.content_sha256,
                }),
                ids: r.uploaded_parts.into_values().collect(),
                hash: r.doc_sha256,
                pub_id: Some(r.pub_id),
                kind: OrphanKind::OrphanedPackage,
            });
        }
    }
    Ok(out)
}
struct Scan<'a> {
    client: &'a SpotCatalogClient,
    t: &'a dyn TelegramTransport,
    head: &'a VerifiedHead,
    messages: BTreeMap<u64, TelegramMessage>,
    live: BTreeSet<u64>,
}
impl Scan<'_> {
    fn protected(&self, e: &Evidence) -> bool {
        if e.ids.is_empty()
            || e.ids.len() > wire::MAX_PARTS_PER_PUBLICATION
            || e.ids.iter().any(|id| self.live.contains(id))
        {
            return true;
        }
        match e.kind {
            OrphanKind::OldMeta => {
                e.hash == self.head.doc_sha256
                    || e.pub_id.as_ref() == Some(&self.head.pointer.pub_id)
            }
            OrphanKind::OrphanedPackage => self.head.snapshot.entries.iter().any(|row| {
                row.kind == SpotEntryKind::Redirect
                    || row.doc_sha256 == e.hash
                    || e.pub_id.as_ref() == Some(&row.pub_id)
            }),
        }
    }
    fn verify(&self, e: &Evidence) -> Result<Option<Option<SpotMetaSnapshot>>, Error> {
        if self.protected(e) {
            return Ok(None);
        }
        let c = self.client;
        let limit = match (c.key.is_raw(), e.kind) {
            (true, OrphanKind::OldMeta) => wire::raw::META_LIMIT,
            (true, OrphanKind::OrphanedPackage) => wire::MAX_ENCRYPTED_TOTAL_BYTES,
            (false, _) => wire::MAX_PART_PNG_BYTES,
        };
        let mut parts = Vec::new();
        let mut size = 0usize;
        for id in &e.ids {
            let Some(doc) = self.messages.get(id).and_then(|m| m.document.as_ref()) else {
                return Ok(None);
            };
            if doc.size_bytes > limit
                || size.saturating_add(doc.size_bytes) > wire::MAX_ENCRYPTED_TOTAL_BYTES
            {
                return Ok(None);
            }
            size += doc.size_bytes;
            let data = self.t.download_document_limited(
                &c.account.session,
                &c.peer.id,
                &doc.doc_id,
                limit,
            )?;
            if data.len() != doc.size_bytes {
                return Ok(None);
            }
            parts.push(data);
        }
        let payload = if c.key.is_raw() {
            if parts.len() != 1 || wire::raw::digest(&parts[0]) != e.hash {
                return Ok(None);
            }
            if e.kind == OrphanKind::OrphanedPackage {
                let Some(a) = e.archive.as_ref() else {
                    return Ok(None);
                };
                if wire::extract_and_verify_raw_archive(
                    &parts[0], &e.hash, &a.content, &a.group, &a.name, &a.version,
                )
                .is_err()
                {
                    return Ok(None);
                }
            }
            parts.pop().ok_or_else(|| refuse("missing GC evidence"))?
        } else {
            let k = match e.kind {
                OrphanKind::OldMeta => SpotDocumentKind::Meta,
                OrphanKind::OrphanedPackage => SpotDocumentKind::Package,
            };
            let slices = parts.iter().map(Vec::as_slice).collect::<Vec<_>>();
            let Ok(doc) = wire::decode_document_parts(
                &slices,
                &c.key,
                Some(&c.repo_id),
                e.pub_id.as_deref(),
                Some(k),
            ) else {
                return Ok(None);
            };
            if doc.doc_sha256 != e.hash {
                return Ok(None);
            }
            doc.plaintext
        };
        if e.kind == OrphanKind::OldMeta {
            let Ok(snap) = SpotMetaSnapshot::from_json_bytes(&payload, Some(&c.repo_id)) else {
                return Ok(None);
            };
            if snap.generation >= self.head.snapshot.generation {
                return Ok(None);
            }
            Ok(Some(Some(snap)))
        } else {
            Ok(Some(None))
        }
    }
}
pub fn plan_channel_gc(
    client: &SpotCatalogClient,
    transport: &dyn TelegramTransport,
) -> Result<GcPlan, Error> {
    plan_channel_gc_with_options(client, transport, false)
}
/// `all_archives` also checks raw posts identified by exact historical META locators and digest.
pub fn plan_channel_gc_with_options(
    c: &SpotCatalogClient,
    t: &dyn TelegramTransport,
    all_archives: bool,
) -> Result<GcPlan, Error> {
    if c.offline {
        return Err(refuse("Spot GC requires a live verified META"));
    }
    let head = c.resolve_head_fresh(None)?;
    let mut live: BTreeSet<u64> = head
        .part_msg_ids
        .iter()
        .copied()
        .chain(head.pointer.msg_id)
        .collect();
    for row in &head.snapshot.entries {
        for loc in &row.part_locators {
            if let Some(id) = loc.strip_prefix("msg:").and_then(|n| n.parse::<u64>().ok()) {
                live.insert(id);
            }
        }
    }
    // Raw/basic-group locators can be publication-relative, not portable message IDs.
    // Keep every matching live digest/publication protected, even when its local ID is unknown.
    let window = scan_history_window(
        &c.account,
        &c.peer.id,
        Some(0),
        100,
        false,
        None,
        None,
        false,
        t,
    )?;
    if window.status != HistoryScanStatus::Complete {
        return Err(refuse("incomplete channel history; no deletion permitted"));
    }
    let mut scan = Scan {
        client: c,
        t,
        head: &head,
        messages: window
            .messages
            .into_iter()
            .map(|m| (m.local_msg_id, m))
            .collect(),
        live,
    };
    for row in &head.snapshot.entries {
        if row.part_locators.iter().any(|s| !s.starts_with("msg:")) {
            let ids = crate::spot::publish::verified_message_ids(
                &c.account, &c.peer, &c.repo_id, &c.key, row, t,
            )
            .map_err(|_| refuse("could not resolve all live package messages"))?;
            scan.live.extend(ids);
        }
    }
    let mut work = evidence(c)?;
    let mut orphans = BTreeMap::new();
    while let Some(e) = work.pop() {
        let Some(snapshot) = scan.verify(&e)? else {
            continue;
        };
        for id in e.ids {
            if let Some(doc) = scan.messages.get(&id).and_then(|m| m.document.as_ref()) {
                orphans.insert(
                    id,
                    OrphanPost {
                        msg_id: id,
                        kind: e.kind,
                        filename: safe_basename(doc.filename.as_ref()),
                        size_bytes: doc.size_bytes,
                    },
                );
            }
        }
        if all_archives
            && c.key.is_raw()
            && !c.peer.kind.uses_per_account_message_ids()
            && let Some(snap) = snapshot
        {
            for row in snap.entries {
                if row.kind != SpotEntryKind::Package
                    || row.part_count != 1
                    || row.part_locators.len() != 1
                {
                    continue;
                }
                if let Some(id) = row.part_locators[0]
                    .strip_prefix("msg:")
                    .and_then(|s| s.parse().ok())
                {
                    work.push(Evidence {
                        archive: Some(ArchiveIdentity {
                            group: row.group,
                            name: row.name,
                            version: row.version,
                            content: row.content_sha256,
                        }),
                        ids: vec![id],
                        hash: row.doc_sha256,
                        pub_id: Some(row.pub_id),
                        kind: OrphanKind::OrphanedPackage,
                    });
                }
            }
        }
    }
    Ok(GcPlan {
        meta_generation: head.snapshot.generation,
        live_msg_count: scan.live.len(),
        scanned_messages: window.scanned_message_count,
        orphans: orphans.into_values().collect(),
        account_id: c.account.account_id.clone(),
        peer_id: c.peer.id.clone(),
        repo_id: c.repo_id.clone(),
        head_sha: head.doc_sha256.clone(),
        all_archives,
    })
}
/// A plan is not deletion authority. Rebuild evidence before acting; never widen the approved set.
pub fn execute_channel_gc(
    c: &SpotCatalogClient,
    plan: &GcPlan,
    t: &dyn TelegramTransport,
) -> Result<Vec<u64>, Error> {
    execute_channel_gc_with_pacing(
        c,
        plan,
        t,
        PacingPolicy::default(),
        &mut std::thread::sleep,
        &mut system_entropy,
    )
}
/// Injectable pacing; preserves GC evidence checks and separately gated deletes.
pub fn execute_channel_gc_with_pacing(
    c: &SpotCatalogClient,
    plan: &GcPlan,
    t: &dyn TelegramTransport,
    policy: PacingPolicy,
    sleep: &mut impl FnMut(std::time::Duration),
    entropy: &mut impl FnMut() -> u64,
) -> Result<Vec<u64>, Error> {
    if c.offline
        || plan.account_id != c.account.account_id
        || plan.peer_id != c.peer.id
        || plan.repo_id != c.repo_id
    {
        return Err(refuse("GC plan does not match the live repository"));
    }
    if plan.orphans.is_empty() {
        return Ok(vec![]);
    }
    let fresh = plan_channel_gc_with_options(c, t, plan.all_archives)?;
    if plan != &fresh {
        return Err(refuse("channel or GC candidates changed; preview again"));
    }
    let ids = plan.orphans.iter().map(|p| p.msg_id).collect::<Vec<_>>();
    let mut deleted = Vec::new();
    let mut pacer = BunchPacer::new(policy, sleep, entropy);
    let result = TelegramBunchQueue::new(ids.chunks(100)).process(
        &mut pacer,
        true,
        |_| "GC messages".into(),
        |batch, _, pacer| {
            let head = c.resolve_head_fresh(Some(plan.meta_generation))?;
            if head.doc_sha256 != plan.head_sha {
                return Err(Error::Io(format!(
                    "META changed during GC; {} deletions confirmed; preview again",
                    deleted.len()
                )));
            }
            let out = t
                .delete_messages(&c.account.session, &c.peer.id, batch)
                .map_err(|e| {
                    // delete_messages can fail during post-delete verification: never replay it.
                    pacer.wait_after_error(&e);
                    Error::Io(format!(
                        "GC stopped after {} confirmed deletions: {e}",
                        deleted.len()
                    ))
                })?;
            let confirmed: BTreeSet<_> = out
                .deleted
                .into_iter()
                .filter(|id| batch.contains(id))
                .collect();
            let complete = out.refused.is_empty() && confirmed.len() == batch.len();
            deleted.extend(confirmed);
            if !complete {
                return Err(Error::Io(format!(
                    "Telegram did not confirm every deletion; {} of {} confirmed",
                    deleted.len(),
                    ids.len()
                )));
            }
            Ok(())
        },
    );
    if let Some((_, error)) = result.failed.into_iter().next() {
        return Err(error);
    }
    Ok(deleted)
}

//! Offline verified head metadata only; never resolve an account session or URL.
use super::{Snapshot, label, local};
use std::fs;
use vibe_core::spot::SpotRegistryConfig;
use vibe_registry::spot::{
    accounts::SpotStorageLayout,
    peers::{CachedHead, parse_head_pointer},
};

pub(super) struct Metadata {
    pub label: String,
    pub packages: usize,
    pub generation: u64,
}

/// Shared across all repositories in a snapshot, not reset for each repo.
pub(super) struct Budget {
    entries: usize,
    bytes: u64,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            entries: 2048,
            bytes: 32 * 1024 * 1024,
        }
    }
}

pub(super) fn repo(
    layout: &SpotStorageLayout,
    snapshot: &Snapshot,
    spot: &SpotRegistryConfig,
    mode: &str,
    budget: &mut Budget,
) -> Option<Metadata> {
    let repo_id = spot.repo_id.as_deref()?;
    let account = snapshot
        .accounts
        .iter()
        .find(|a| match spot.account.as_deref() {
            None | Some("default") => a.is_default,
            Some(alias) => a.alias == alias || a.id == alias,
        })?;
    let dir = layout.account_cache_dir(&account.id).ok()?;
    if dir
        .ancestors()
        .any(|p| fs::symlink_metadata(p).is_ok_and(|m| vibe_reflink::is_symlink_or_junction(&m)))
    {
        return None;
    }
    let children = fs::read_dir(dir).ok()?;
    let file = match mode {
        "raw" => "raw-head.json",
        "plain" => "plain-head.json",
        _ => "head.json",
    };
    let mut found = None;
    for child in children {
        budget.entries = budget.entries.checked_sub(1)?;
        let child = child.ok()?;
        if !child.file_type().ok()?.is_dir() {
            continue;
        }
        let path = child.path().join(file);
        if !local::regular(&path) {
            continue;
        }
        let bytes = fs::symlink_metadata(&path).ok()?.len();
        if bytes > 16 * 1024 * 1024 {
            continue;
        }
        let limit = budget.bytes.min(16 * 1024 * 1024);
        if bytes > limit {
            budget.bytes = 0;
            return None;
        }
        let data = local::read_bounded(&path, limit).ok()??;
        budget.bytes = budget.bytes.checked_sub(data.len() as u64)?;
        let Some(head) = load_head(&data, repo_id, &child.file_name().to_string_lossy()) else {
            continue;
        };
        // Multiple peers claiming the same repository are ambiguous, never pick one.
        if found.is_some() {
            return None;
        }
        found = Some(Metadata {
            label: label(&head.peer.title),
            packages: head.snapshot.entries.len(),
            generation: head.snapshot.generation,
        });
    }
    found
}

fn load_head(bytes: &[u8], repo_id: &str, peer_id: &str) -> Option<CachedHead> {
    let head: CachedHead = serde_json::from_slice(bytes).ok()?;
    head.snapshot.validate(Some(repo_id)).ok()?;
    if head.peer.id.0 != peer_id || !head.peer.kind.is_supported_for_spot() {
        return None;
    }
    // Reuse the canonical pointer parser to enforce peer binding and wire limits.
    let pointer = parse_head_pointer(&head.pointer.format_marker(), &head.peer.id).ok()?;
    if pointer != head.pointer
        || head.doc_sha256.len() != 64
        || !head.doc_sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || !head.doc_sha256.starts_with(&head.pointer.doc_sha256_prefix)
        || head.part_msg_ids.len() != usize::from(head.pointer.part_count)
        || head.part_msg_ids.contains(&0)
    {
        return None;
    }
    Some(head)
}

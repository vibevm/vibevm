specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use super::inventory::{self, Category};
use super::*;
use anyhow::{Context, ensure};
use std::collections::BTreeSet;

pub fn prune_cache_entries(
    settings: &Path,
    selection: &CachePruneSelection,
) -> Result<CachePruneReport, CacheError> {
    let inventory = inspect_local_cache(settings)?;
    prune_cache_entries_checked(settings, selection, &inventory.fingerprint)
}
/// Delete only identities reviewed by the caller; never accept filesystem paths.
pub fn prune_cache_entries_checked(
    settings: &Path,
    selection: &CachePruneSelection,
    expected_inventory_hash: &str,
) -> Result<CachePruneReport, CacheError> {
    ensure!(
        !(selection.thumbnails_only && selection.peers_only),
        "conflicting cache categories"
    );
    ensure!(
        selection.all
            || !selection.repos.is_empty()
            || !selection.packages.is_empty()
            || selection.thumbnails_only
            || selection.peers_only,
        "empty cache selection"
    );
    let p = project(settings)?;
    let _lock = p.lock("spot-cache-prune.lock")?;
    let scan = inventory::scan(settings)?;
    ensure!(
        inventory::fingerprint(&scan) == expected_inventory_hash,
        "cache changed since review; inspect again"
    );
    let mut selected = BTreeSet::new();
    for query in &selection.repos {
        let matches: Vec<_> = scan
            .buckets
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.id == *query
                    || b.snapshot.as_ref().is_some_and(|s| {
                        s.repo_id == *query
                            || scan
                                .bindings
                                .iter()
                                .any(|(a, r)| a == query && r == &s.repo_id)
                            || (s.repo_alias.as_ref() == Some(query)
                                && !scan.bindings.iter().any(|(a, _)| a == query))
                    })
            })
            .map(|(i, _)| i)
            .collect();
        ensure!(!matches.is_empty(), "cache repository selection is stale");
        let ids: BTreeSet<_> = matches
            .iter()
            .filter_map(|i| scan.buckets[*i].snapshot.as_ref().map(|s| &s.repo_id))
            .collect();
        ensure!(ids.len() <= 1, "ambiguous repository alias");
        selected.extend(matches);
    }
    let global_category = selection.repos.is_empty()
        && selection.packages.is_empty()
        && (selection.thumbnails_only || selection.peers_only);
    if selection.all || global_category {
        selected.extend(0..scan.buckets.len());
    }
    // Validate every exact coordinate and expected content digest before deleting anything.
    for package in &selection.packages {
        ensure!(
            digest_valid(&package.content_sha256),
            "invalid selected digest"
        );
        ensure!(
            scan.buckets
                .iter()
                .any(|b| b
                    .snapshot
                    .as_ref()
                    .is_some_and(
                        |s| (s.repo_id == package.repo_id || b.id == package.repo_id)
                            && s.entries.iter().any(|e| matches_package(package, e))
                    )),
            "package selection changed since inspection"
        );
    }
    let mut candidates = Vec::new();
    for file in &scan.files {
        if selection.thumbnails_only && file.category != Category::Thumbnail {
            continue;
        }
        if selection.peers_only && file.category != Category::Peer {
            continue;
        }
        let references: Vec<_> = scan
            .buckets
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.snapshot
                    .as_ref()
                    .is_some_and(|s| inventory::referenced(file, s))
            })
            .filter(|(_, b)| {
                inventory::belongs(file, b)
                    || file.path.starts_with("tg/cache/mirrors/blobs/")
                    || file.path.starts_with("tg/cache/mirrors/covers/")
            })
            .collect();
        let direct = selection.all
            || selected
                .iter()
                .any(|i| inventory::belongs(file, &scan.buckets[*i]));
        let package_selected = selection.packages.iter().any(|s| {
            inventory::file_digest(file) == Some(s.content_sha256.as_str())
                && references.iter().any(|(_, b)| {
                    b.snapshot
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.repo_id == s.repo_id || b.id == s.repo_id)
                })
        });
        let shared_selected = !references.is_empty()
            && references.iter().all(|(i, b)| {
                selected.contains(i)
                    || b.snapshot.as_ref().is_some_and(|snapshot| {
                        snapshot
                            .entries
                            .iter()
                            .filter(|e| {
                                Some(e.content_sha256.as_str()) == inventory::file_digest(file)
                            })
                            .all(|e| {
                                selection.packages.iter().any(|s| {
                                    (s.repo_id == snapshot.repo_id || s.repo_id == b.id)
                                        && matches_package(s, e)
                                })
                            })
                    })
            });
        // Metadata and miscellaneous peer files are never removed by package-only selection.
        let eligible = if matches!(file.category, Category::Blob | Category::Thumbnail) {
            (direct || package_selected || shared_selected)
                && (references.is_empty() || shared_selected)
        } else {
            // Coexisting raw/plain/encrypted heads share a physical peer bucket.
            // A selection of one logical repository cannot erase another's META/history.
            direct
                && scan
                    .buckets
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| inventory::belongs(file, b))
                    .all(|(i, _)| selected.contains(&i))
        };
        if eligible {
            candidates.push(file);
        }
    }
    // Pin and validate every parent/name before any mutation; a changed inventory aborts.
    let mut removals = Vec::new();
    for file in &candidates {
        let (parent, name) = file.path.rsplit_once('/').context("invalid cache path")?;
        let parts: Vec<_> = parent.split('/').collect();
        let dir = p.dir(&parts, false)?;
        let digest = p
            .digest_file_in(&dir, name)?
            .context("selected file disappeared")?;
        ensure!(
            digest.len == file.bytes && digest.sha256 == file.digest,
            "selected file changed since review"
        );
        removals.push((dir, name.to_string(), file));
    }
    ensure!(
        inventory::fingerprint(&inventory::scan(settings)?) == expected_inventory_hash,
        "cache changed before deletion"
    );
    let mut report = CachePruneReport::default();
    for (dir, name, file) in removals {
        let digest = p
            .digest_file_in(&dir, &name)?
            .context("selected file disappeared")?;
        ensure!(
            digest.len == file.bytes && digest.sha256 == file.digest,
            "selected file changed before deletion"
        );
        // The parent capability is retained across validation and unlink. Even if an
        // ancestor is renamed or replaced with a symlink, unlink stays inside it.
        if p.remove_file_in(&dir, &name)? {
            report.removed_files += 1;
            report.freed_bytes += file.bytes;
        }
    }
    Ok(report)
}
fn matches_package(selection: &PackageSelection, entry: &MirrorEntry) -> bool {
    selection.group == entry.group
        && selection.name == entry.name
        && selection.version == entry.version
        && selection.content_sha256 == entry.content_sha256
}

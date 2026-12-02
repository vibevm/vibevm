specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use super::*;
use crate::spot::wire::extract_verified_package;
use anyhow::{Context, bail, ensure};
use sha2::{Digest, Sha256};
use vibe_safefs::Project;

pub(super) fn validate(snapshot: &MirrorSnapshot) -> Result<(), CacheError> {
    component(&snapshot.repo_id)?;
    ensure!(
        !["blobs", "covers"].contains(&snapshot.repo_id.as_str()),
        "reserved mirror identity"
    );
    component(&snapshot.account_id)?;
    ensure!(
        snapshot.entries.len() <= MAX_FILES,
        "too many mirror entries"
    );
    let mut coords = std::collections::BTreeSet::new();
    for entry in &snapshot.entries {
        component(&entry.group)?;
        component(&entry.name)?;
        ensure!(
            semver::Version::parse(&entry.version).is_ok(),
            "invalid package version"
        );
        ensure!(
            digest_valid(&entry.content_sha256),
            "invalid content digest"
        );
        ensure!(
            coords.insert((&entry.group, &entry.name, &entry.version)),
            "duplicate mirror coordinate"
        );
    }
    Ok(())
}
/// Persist only recovery metadata. No transport routes, keys, locators or peer credentials.
pub fn store_mirror_snapshot(settings: &Path, snapshot: &MirrorSnapshot) -> Result<(), CacheError> {
    validate(snapshot)?;
    let bytes = serde_json::to_vec(snapshot)?;
    ensure!(bytes.len() <= MAX_META, "mirror metadata exceeds bound");
    let p = project(settings)?;
    let _lock = p.lock("spot-cache-prune.lock")?;
    let dir = p.dir(&["tg", "cache", "mirrors", &snapshot.repo_id], true)?;
    p.write_atomic_durable_in(&dir, "snapshot.json", &bytes)?;
    p.write_atomic_durable_in(
        &dir,
        "snapshot.sha256",
        format!("{:x}", Sha256::digest(&bytes)).as_bytes(),
    )?;
    Ok(())
}
pub fn load_mirror_snapshot(settings: &Path, source: &str) -> Result<MirrorSnapshot, CacheError> {
    let inventory = super::inventory::scan(settings)?;
    let mut matches = std::collections::BTreeMap::new();
    for bucket in &inventory.buckets {
        let Some(snapshot) = &bucket.snapshot else {
            continue;
        };
        let alias_match = inventory
            .bindings
            .iter()
            .any(|(alias, id)| alias == source && id == &snapshot.repo_id);
        let historical_alias = snapshot.repo_alias.as_deref() == Some(source)
            && !inventory.bindings.iter().any(|(alias, _)| alias == source);
        if bucket.id == source || snapshot.repo_id == source || alias_match || historical_alias {
            let mirror = bucket.prefix.starts_with("tg/cache/mirrors/");
            match matches.entry(snapshot.repo_id.clone()) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert((mirror, snapshot));
                }
                std::collections::btree_map::Entry::Occupied(mut slot) => {
                    if mirror || (!slot.get().0 && slot.get().1.generation < snapshot.generation) {
                        slot.insert((mirror, snapshot));
                    }
                }
            }
        }
    }
    ensure!(matches.len() == 1, "cache source missing or ambiguous");
    Ok(matches
        .values()
        .next()
        .context("missing cache source")?
        .1
        .clone())
}
pub fn store_cached_archive(settings: &Path, digest: &str, bytes: &[u8]) -> Result<(), CacheError> {
    ensure!(digest_valid(digest), "invalid content digest");
    ensure!(bytes.len() <= MAX_ARCHIVE, "archive exceeds bound");
    extract_verified_package(bytes, None, None, None, Some(digest))?;
    let p = project(settings)?;
    let _lock = p.lock("spot-cache-prune.lock")?;
    let dir = p.dir(&["tg", "cache", "mirrors", "blobs"], true)?;
    let sha = format!("{:x}", Sha256::digest(bytes));
    p.write_atomic_durable_in(&dir, &format!("{digest}.tar.gz"), bytes)?;
    p.write_atomic_durable_in(&dir, &format!("{digest}.sha256"), sha.as_bytes())?;
    Ok(())
}
pub fn read_cached_archive(settings: &Path, digest: &str) -> Result<Option<Vec<u8>>, CacheError> {
    ensure!(digest_valid(digest), "invalid content digest");
    let scan = super::inventory::scan(settings)?;
    let p = project(settings)?;
    // Prefer durable mirrors, then legacy peer archives, then safely repack the
    // extracted store against the canonical tree digest. Corruption never falls back.
    let mirror = format!("tg/cache/mirrors/blobs/{digest}.tar.gz");
    let candidates = std::iter::once(mirror.clone()).chain(
        scan.files
            .iter()
            .filter(|f| {
                f.path.ends_with(".tar.gz") && super::inventory::file_digest(f) == Some(digest)
            })
            .map(|f| f.path.clone()),
    );
    for path in candidates {
        if let Some(bytes) = p.read_file_bounded(&path, MAX_ARCHIVE)? {
            if path == mirror {
                let expected = p
                    .read_file_bounded(&format!("tg/cache/mirrors/blobs/{digest}.sha256"), 64)?
                    .context("mirror archive missing byte digest")?;
                ensure!(
                    expected == format!("{:x}", Sha256::digest(&bytes)).as_bytes(),
                    "cached archive byte SHA-256 mismatch"
                );
            }
            extract_verified_package(&bytes, None, None, None, Some(digest))?;
            return Ok(Some(bytes));
        }
    }
    for entry in scan
        .buckets
        .iter()
        .filter_map(|b| b.snapshot.as_ref())
        .flat_map(|s| &s.entries)
        .filter(|e| e.content_sha256 == digest)
    {
        if let Some(bytes) = super::local_store::recover(settings, entry)? {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}
pub fn store_cached_cover(settings: &Path, digest: &str, bytes: &[u8]) -> Result<(), CacheError> {
    ensure!(digest_valid(digest), "invalid content digest");
    ensure!(bytes.len() <= MAX_META, "cover exceeds bound");
    let p = project(settings)?;
    let _lock = p.lock("spot-cache-prune.lock")?;
    let dir = p.dir(&["tg", "cache", "mirrors", "covers"], true)?;
    p.write_atomic_durable_in(&dir, &format!("{digest}.png"), bytes)?;
    Ok(())
}
pub fn read_cached_cover(settings: &Path, digest: &str) -> Result<Option<Vec<u8>>, CacheError> {
    ensure!(digest_valid(digest), "invalid content digest");
    let p = project(settings)?;
    if let Some(bytes) =
        p.read_file_bounded(&format!("tg/cache/mirrors/covers/{digest}.png"), MAX_META)?
    {
        return Ok(Some(bytes));
    }
    let scan = super::inventory::scan(settings)?;
    for file in scan.files.iter().filter(|f| {
        f.category == super::inventory::Category::Thumbnail
            && super::inventory::file_digest(f) == Some(digest)
    }) {
        if let Some(bytes) = p.read_file_bounded(&file.path, MAX_META)? {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

pub(super) fn parse_snapshot(
    p: &Project,
    path: &str,
    legacy: bool,
    account: &str,
) -> Result<MirrorSnapshot, CacheError> {
    let bytes = p
        .read_file_bounded(path, MAX_META)?
        .context("META disappeared")?;
    let snapshot = if legacy {
        #[derive(Deserialize)]
        struct Legacy {
            snapshot: crate::spot::wire::SpotMetaSnapshot,
        }
        let old: Legacy = serde_json::from_slice(&bytes)?;
        old.snapshot.validate(None)?;
        MirrorSnapshot {
            repo_id: old.snapshot.repo_id,
            generation: old.snapshot.generation,
            account_id: account.to_owned(),
            repo_alias: None,
            entries: old
                .snapshot
                .entries
                .into_iter()
                .filter(|e| e.kind == crate::spot::wire::SpotEntryKind::Package)
                .map(|e| MirrorEntry {
                    group: e.group,
                    name: e.name,
                    version: e.version,
                    content_sha256: e.content_sha256,
                    description: e.description,
                })
                .collect(),
        }
    } else {
        let parent = path.rsplit_once('/').context("invalid snapshot path")?.0;
        let expected = p
            .read_file_bounded(&format!("{parent}/snapshot.sha256"), 64)?
            .context("snapshot byte digest missing")?;
        ensure!(
            expected == format!("{:x}", Sha256::digest(&bytes)).as_bytes(),
            "snapshot SHA-256 mismatch"
        );
        serde_json::from_slice(&bytes)?
    };
    if validate(&snapshot).is_err() {
        bail!("invalid recovery metadata");
    }
    Ok(snapshot)
}

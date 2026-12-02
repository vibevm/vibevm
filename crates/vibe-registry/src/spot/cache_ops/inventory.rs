specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use super::*;
use anyhow::{Context, ensure};
use sha2::{Digest, Sha256};
use vibe_safefs::{Pinned, Project};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    Meta,
    Blob,
    Thumbnail,
    Peer,
}
pub(super) struct File {
    pub path: String,
    pub bytes: u64,
    pub digest: [u8; 32],
    pub category: Category,
    pub content: Option<String>,
}
pub(super) struct Bucket {
    pub id: String,
    pub prefix: String,
    pub account: String,
    pub snapshot: Option<MirrorSnapshot>,
}
pub(super) struct Scan {
    pub files: Vec<File>,
    pub buckets: Vec<Bucket>,
    pub bindings: Vec<(String, String)>,
    pub accounts: Vec<(String, String)>,
}
fn category(name: &str) -> Category {
    if matches!(
        name,
        "snapshot.json" | "snapshot.sha256" | "head.json" | "plain-head.json" | "raw-head.json"
    ) {
        Category::Meta
    } else if name.ends_with(".tar.gz") || name.ends_with(".sha256") {
        Category::Blob
    } else if name.ends_with(".png")
        || name.ends_with(".jpg")
        || name.ends_with(".jpeg")
        || (name.starts_with("preview_") && name.ends_with(".img"))
    {
        Category::Thumbnail
    } else {
        Category::Peer
    }
}
fn walk(
    p: &Project,
    dir: &Pinned,
    prefix: &str,
    depth: usize,
    files: &mut Vec<File>,
    budget: &mut u64,
    visited: &mut usize,
) -> Result<(), CacheError> {
    ensure!(depth <= 8, "cache nesting exceeds bound");
    for name in p.child_names_bounded(dir, MAX_FILES)? {
        *visited += 1;
        ensure!(*visited <= MAX_FILES, "cache entry count exceeds bound");
        let path = format!("{prefix}/{name}");
        // Both directory and file opens are descriptor-relative and no-follow.
        if let Ok(child) = dir.open_child(&name) {
            walk(p, &child, &path, depth + 1, files, budget, visited)?;
        } else {
            let snapshot = p
                .read_file_snapshot_bounded_in(dir, &name, MAX_ARCHIVE)?
                .context("cache file disappeared")?;
            let digest: [u8; 32] = Sha256::digest(&snapshot.bytes).into();
            *budget = budget
                .checked_add(snapshot.size)
                .context("cache size overflow")?;
            ensure!(
                *budget <= 4 * 1024 * 1024 * 1024,
                "cache inspection byte bound exceeded"
            );
            files.push(File {
                path,
                bytes: snapshot.size,
                digest,
                category: category(&name),
                content: None,
            });
        }
    }
    Ok(())
}
pub(super) fn scan(settings: &Path) -> Result<Scan, CacheError> {
    let p = project(settings)?;
    let mut scan = Scan {
        files: vec![],
        buckets: vec![],
        bindings: vec![],
        accounts: vec![],
    };
    let Some(root) = p.dir_if_present(&["tg", "cache"])? else {
        return Ok(scan);
    };
    walk(&p, &root, "tg/cache", 0, &mut scan.files, &mut 0, &mut 0)?;
    scan.files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut prefixes = std::collections::BTreeSet::new();
    for file in &scan.files {
        let parts: Vec<_> = file.path.split('/').collect();
        if parts.len() >= 5 {
            let prefix = parts[..4].join("/");
            component(parts[2])?;
            component(parts[3])?;
            if parts[2] == "mirrors" && ["blobs", "covers"].contains(&parts[3]) {
                continue;
            }
            prefixes.insert(prefix);
        } else {
            prefixes.insert(parent(&file.path).to_owned());
        }
    }
    // Empty buckets still matter to the inspector.
    for account in p.child_names_bounded(&root, MAX_FILES)? {
        if let Ok(account_dir) = root.open_child(&account) {
            for peer in p.child_names_bounded(&account_dir, MAX_FILES)? {
                if account == "mirrors" && ["blobs", "covers"].contains(&peer.as_str()) {
                    continue;
                }
                if account_dir.open_child(&peer).is_ok() {
                    prefixes.insert(format!("tg/cache/{account}/{peer}"));
                }
            }
        }
    }
    for prefix in prefixes {
        let parts: Vec<_> = prefix.split('/').collect();
        let account = if parts.len() > 2 && parts[2] != "mirrors" {
            parts[2]
        } else {
            "unknown"
        }
        .to_owned();
        let mut snapshots = Vec::new();
        let meta_paths: Vec<_> = scan
            .files
            .iter()
            .filter(|f| {
                f.category == Category::Meta
                    && !f.path.ends_with(".sha256")
                    && parent(&f.path) == prefix
            })
            .map(|f| f.path.clone())
            .collect();
        for path in meta_paths {
            if !path.ends_with("/snapshot.json") {
                #[derive(Deserialize)]
                struct Legacy {
                    snapshot: crate::spot::wire::SpotMetaSnapshot,
                }
                let bytes = p
                    .read_file_bounded(&path, MAX_META)?
                    .context("META disappeared")?;
                let legacy: Legacy = serde_json::from_slice(&bytes)?;
                for entry in &legacy.snapshot.entries {
                    let identity = serde_json::to_vec(entry)?;
                    let preview = format!("{prefix}/preview_{:x}.img", Sha256::digest(&identity));
                    if let Some(preview_file) = scan.files.iter_mut().find(|f| f.path == preview) {
                        preview_file.content = Some(entry.content_sha256.clone());
                    }
                }
            }
            snapshots.push(super::storage::parse_snapshot(
                &p,
                &path,
                !path.ends_with("/snapshot.json"),
                &account,
            )?);
        }
        if snapshots.is_empty() {
            let mut hasher = Sha256::new();
            hasher.update(prefix.as_bytes());
            scan.buckets.push(Bucket {
                id: format!("bucket-{:x}", hasher.finalize()),
                prefix,
                account: account.clone(),
                snapshot: None,
            });
        } else {
            // Multiple protection-mode heads can coexist in one peer bucket.
            for snapshot in snapshots {
                let mut hasher = Sha256::new();
                hasher.update(prefix.as_bytes());
                hasher.update(snapshot.repo_id.as_bytes());
                scan.buckets.push(Bucket {
                    id: format!("bucket-{:x}", hasher.finalize()),
                    prefix: prefix.clone(),
                    account: account.clone(),
                    snapshot: Some(snapshot),
                });
            }
        }
    }
    // Account-less global mirror blobs remain visible after their last META is pruned.
    if scan.files.iter().any(|f| {
        f.path.starts_with("tg/cache/mirrors/blobs/")
            || f.path.starts_with("tg/cache/mirrors/covers/")
    }) {
        scan.buckets.push(Bucket {
            id: "unreferenced-mirror-data".into(),
            prefix: "tg/cache/mirrors".into(),
            account: "unknown".into(),
            snapshot: None,
        });
    }
    if let Some(raw) = p.read_file_bounded("registry.toml", MAX_META)? {
        let value: toml::Value = toml::from_str(std::str::from_utf8(&raw)?)?;
        collect_bindings(&value, None, &mut scan.bindings);
    }
    if let Some(raw) = p.read_file_bounded("tg/private/accounts.toml", MAX_META)? {
        #[derive(Deserialize)]
        struct Accounts {
            #[serde(default)]
            accounts: Vec<Label>,
        }
        #[derive(Deserialize)]
        struct Label {
            account_id: String,
            alias: String,
        }
        let manifest: Accounts = toml::from_str(std::str::from_utf8(&raw)?)?;
        for account in manifest.accounts {
            component(&account.account_id)?;
            scan.accounts.push((account.account_id, account.alias));
        }
    }
    Ok(scan)
}
fn collect_bindings(value: &toml::Value, _alias: Option<&str>, out: &mut Vec<(String, String)>) {
    if let Some(table) = value.as_table() {
        if let Some(alias) = table.get("name").and_then(toml::Value::as_str) {
            let repo = table
                .get("repo_id")
                .and_then(toml::Value::as_str)
                .or_else(|| {
                    table
                        .get("spot")
                        .and_then(|v| v.get("repo_id"))
                        .and_then(toml::Value::as_str)
                });
            if let Some(repo) = repo {
                out.push((alias.to_owned(), repo.to_owned()));
            }
        }
        for value in table.values() {
            collect_bindings(value, None, out);
        }
    } else if let Some(array) = value.as_array() {
        for value in array {
            collect_bindings(value, None, out);
        }
    }
}
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}
pub(super) fn belongs(file: &File, bucket: &Bucket) -> bool {
    if bucket.prefix.split('/').count() <= 3 {
        return parent(&file.path) == bucket.prefix;
    }
    if bucket.id == "unreferenced-mirror-data" {
        return file.path.starts_with("tg/cache/mirrors/blobs/")
            || file.path.starts_with("tg/cache/mirrors/covers/");
    }
    parent(&file.path) == bucket.prefix || file.path.starts_with(&format!("{}/", bucket.prefix))
}
pub(super) fn file_digest(file: &File) -> Option<&str> {
    if let Some(content) = &file.content {
        return Some(content);
    }
    let name = file.path.rsplit('/').next()?;
    let digest = name
        .strip_suffix(".tar.gz")
        .or_else(|| name.strip_suffix(".sha256"))
        .or_else(|| name.strip_suffix(".png"))
        .or_else(|| name.strip_suffix(".jpg"))?;
    let digest = digest.rsplit('_').next()?;
    digest_valid(digest).then_some(digest)
}
pub(super) fn referenced(file: &File, snapshot: &MirrorSnapshot) -> bool {
    file_digest(file)
        .is_some_and(|digest| snapshot.entries.iter().any(|e| e.content_sha256 == digest))
}
pub(super) fn fingerprint(scan: &Scan) -> String {
    let mut hasher = Sha256::new();
    for file in &scan.files {
        hasher.update(file.path.as_bytes());
        hasher.update([0]);
        hasher.update(file.bytes.to_le_bytes());
        hasher.update(file.digest);
    }
    for (alias, repo) in &scan.bindings {
        hasher.update(alias.as_bytes());
        hasher.update([0]);
        hasher.update(repo.as_bytes());
        hasher.update([0]);
    }
    format!("{:x}", hasher.finalize())
}
pub fn inspect_local_cache(settings: &Path) -> Result<CacheInventory, CacheError> {
    let scan = scan(settings)?;
    let mut output = CacheInventory {
        fingerprint: fingerprint(&scan),
        ..Default::default()
    };
    for bucket in &scan.buckets {
        let mut row = CachedRepository {
            cache_id: bucket.id.clone(),
            account_id: bucket.account.clone(),
            ..Default::default()
        };
        if let Some(snapshot) = &bucket.snapshot {
            row.repo_id = snapshot.repo_id.clone();
            row.account_id = snapshot.account_id.clone();
            row.repo_alias = scan
                .bindings
                .iter()
                .find(|(_, id)| id == &row.repo_id)
                .map(|(alias, _)| alias.clone())
                .unwrap_or_else(|| {
                    snapshot
                        .repo_alias
                        .clone()
                        .unwrap_or_else(|| format!("orphan/unregistered ({})", row.repo_id))
                });
            row.meta_generation = Some(snapshot.generation);
            row.meta_entries_count = snapshot.entries.len();
            for entry in &snapshot.entries {
                let matching: Vec<_> = scan
                    .files
                    .iter()
                    .filter(|f| {
                        file_digest(f) == Some(entry.content_sha256.as_str())
                            && (belongs(f, bucket) || f.path.starts_with("tg/cache/mirrors/"))
                    })
                    .collect();
                let archive = matching.iter().find(|f| f.path.ends_with(".tar.gz"));
                let cover_bytes = matching
                    .iter()
                    .filter(|f| f.category == Category::Thumbnail)
                    .map(|f| f.bytes)
                    .sum();
                let recoverable_from_store =
                    archive.is_none() && super::local_store::recover(settings, entry)?.is_some();
                row.cached_packages.push(CachedPackage {
                    group: entry.group.clone(),
                    name: entry.name.clone(),
                    version: entry.version.clone(),
                    content_sha256: entry.content_sha256.clone(),
                    local_archive_present: archive.is_some() || recoverable_from_store,
                    recoverable_from_store,
                    archive_bytes: archive.map_or(0, |f| f.bytes),
                    cached_cover_present: cover_bytes > 0,
                    cover_bytes,
                });
            }
        } else {
            row.repo_id = bucket.id.clone();
            row.repo_alias = format!("orphan/unregistered ({})", bucket.id);
        }
        for file in scan.files.iter().filter(|f| belongs(f, bucket)) {
            // Global mirror data is assigned once, to its explicit shared-data bucket.
            if bucket.snapshot.is_some() && file.path.starts_with("tg/cache/mirrors/blobs/") {
                continue;
            }
            match file.category {
                Category::Meta => row.meta_bytes += file.bytes,
                Category::Blob => row.blob_bytes += file.bytes,
                Category::Thumbnail => row.thumbnail_bytes += file.bytes,
                Category::Peer => row.peer_cache_bytes += file.bytes,
            }
        }
        row.account_alias = scan
            .accounts
            .iter()
            .find(|(id, _)| id == &row.account_id)
            .map(|(_, alias)| alias.clone());
        row.total_bytes =
            row.meta_bytes + row.blob_bytes + row.thumbnail_bytes + row.peer_cache_bytes;
        output.repositories.push(row);
    }
    output.total_bytes = scan.files.iter().map(|f| f.bytes).sum();
    Ok(output)
}

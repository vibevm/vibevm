use super::*;
use crate::spot::wire::pack_package_dir;
fn fixture() -> (tempfile::TempDir, MirrorSnapshot, Vec<u8>) {
    let settings = tempfile::tempdir().unwrap();
    let package = tempfile::tempdir().unwrap();
    std::fs::write(
        package.path().join("vibe.toml"),
        "[package]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"1.0.0\"\nkind = \"tool\"\n",
    )
    .unwrap();
    let (bytes, digest) = pack_package_dir(package.path()).unwrap();
    let snapshot = MirrorSnapshot {
        repo_id: "0123456789abcdef0123456789abcdef".into(),
        generation: 2,
        account_id: "account-a".into(),
        repo_alias: Some("old".into()),
        entries: vec![MirrorEntry {
            group: "org.example".into(),
            name: "demo".into(),
            version: "1.0.0".into(),
            content_sha256: digest,
            description: Some("demo".into()),
        }],
    };
    store_mirror_snapshot(settings.path(), &snapshot).unwrap();
    (settings, snapshot, bytes)
}
#[test]
fn inventory_offline_exact_sizes_missing_and_cover() {
    let (settings, snapshot, bytes) = fixture();
    let before = inspect_local_cache(settings.path()).unwrap();
    assert!(!before.repositories[0].cached_packages[0].local_archive_present);
    let digest = &snapshot.entries[0].content_sha256;
    store_cached_archive(settings.path(), digest, &bytes).unwrap();
    store_cached_cover(settings.path(), digest, b"cover").unwrap();
    let after = inspect_local_cache(settings.path()).unwrap();
    let repo = after
        .repositories
        .iter()
        .find(|r| r.repo_id == snapshot.repo_id)
        .unwrap();
    assert_eq!(repo.cached_packages[0].archive_bytes, bytes.len() as u64);
    assert_eq!(repo.cached_packages[0].cover_bytes, 5);
    assert!(repo.cached_packages[0].local_archive_present);
    assert_eq!(
        after.total_bytes - before.total_bytes,
        bytes.len() as u64 + 64 + 5
    );
    assert_eq!(
        load_mirror_snapshot(settings.path(), "old").unwrap(),
        snapshot
    );
}
#[test]
fn prune_package_keeps_meta_and_unselected_shared_blob() {
    let (settings, snapshot, bytes) = fixture();
    let digest = &snapshot.entries[0].content_sha256;
    store_cached_archive(settings.path(), digest, &bytes).unwrap();
    store_cached_cover(settings.path(), digest, b"cover").unwrap();
    let mut second = snapshot.clone();
    second.repo_id = "1123456789abcdef0123456789abcdef".into();
    second.repo_alias = Some("second".into());
    store_mirror_snapshot(settings.path(), &second).unwrap();
    let entry = &snapshot.entries[0];
    let selected = PackageSelection {
        repo_id: snapshot.repo_id.clone(),
        group: entry.group.clone(),
        name: entry.name.clone(),
        version: entry.version.clone(),
        content_sha256: digest.clone(),
    };
    let selection = CachePruneSelection {
        packages: vec![selected],
        ..Default::default()
    };
    assert_eq!(
        prune_cache_entries(settings.path(), &selection)
            .unwrap()
            .removed_files,
        0
    );
    assert!(
        read_cached_archive(settings.path(), digest)
            .unwrap()
            .is_some()
    );
    let selection = CachePruneSelection {
        repos: vec![snapshot.repo_id.clone(), second.repo_id.clone()],
        thumbnails_only: true,
        ..Default::default()
    };
    assert_eq!(
        prune_cache_entries(settings.path(), &selection)
            .unwrap()
            .freed_bytes,
        5
    );
    assert!(load_mirror_snapshot(settings.path(), "old").is_ok());
    assert!(
        read_cached_cover(settings.path(), digest)
            .unwrap()
            .is_none()
    );
}
#[test]
fn corrupt_archive_and_stale_review_fail_closed() {
    let (settings, snapshot, bytes) = fixture();
    let digest = &snapshot.entries[0].content_sha256;
    store_cached_archive(settings.path(), digest, &bytes).unwrap();
    let reviewed = inspect_local_cache(settings.path()).unwrap();
    std::fs::write(
        settings
            .path()
            .join(format!("tg/cache/mirrors/blobs/{digest}.tar.gz")),
        b"tampered",
    )
    .unwrap();
    assert!(read_cached_archive(settings.path(), digest).is_err());
    assert!(
        prune_cache_entries_checked(
            settings.path(),
            &CachePruneSelection {
                all: true,
                ..Default::default()
            },
            &reviewed.fingerprint
        )
        .is_err()
    );
    assert!(load_mirror_snapshot(settings.path(), "old").is_ok());
}
#[test]
fn orphan_peer_files_and_categories() {
    let settings = tempfile::tempdir().unwrap();
    let bucket = settings.path().join("tg/cache/removed/peer1");
    std::fs::create_dir_all(&bucket).unwrap();
    std::fs::write(bucket.join("cover.png"), b"cover").unwrap();
    std::fs::write(bucket.join("history.json"), b"peer").unwrap();
    let inventory = inspect_local_cache(settings.path()).unwrap();
    assert_eq!(inventory.total_bytes, 9);
    assert_eq!(inventory.repositories.len(), 1);
    assert!(
        inventory.repositories[0]
            .repo_alias
            .starts_with("orphan/unregistered")
    );
    assert_eq!(
        prune_cache_entries(
            settings.path(),
            &CachePruneSelection {
                peers_only: true,
                ..Default::default()
            }
        )
        .unwrap()
        .freed_bytes,
        4
    );
    assert!(bucket.join("cover.png").exists());
    assert!(
        prune_cache_entries(
            settings.path(),
            &CachePruneSelection {
                repos: vec!["../outside".into()],
                ..Default::default()
            }
        )
        .is_err()
    );
}
#[test]
fn unreferenced_bucket_cannot_delete_live_snapshot_or_shared_archive() {
    let (settings, snapshot, bytes) = fixture();
    let digest = &snapshot.entries[0].content_sha256;
    store_cached_archive(settings.path(), digest, &bytes).unwrap();
    let report = prune_cache_entries(
        settings.path(),
        &CachePruneSelection {
            repos: vec!["unreferenced-mirror-data".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.removed_files, 0);
    assert!(load_mirror_snapshot(settings.path(), "old").is_ok());
    assert!(
        read_cached_archive(settings.path(), digest)
            .unwrap()
            .is_some()
    );
}
#[test]
fn local_store_recovery_is_verified_and_never_pruned() {
    let (settings, snapshot, bytes) = fixture();
    let entry = &snapshot.entries[0];
    let stage = crate::spot::wire::extract_verified_package(
        &bytes,
        None,
        None,
        None,
        Some(&entry.content_sha256),
    )
    .unwrap();
    let destination = settings.path().join("cache/org.example/demo/v1.0.0");
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::copy(
        stage.root().join("vibe.toml"),
        destination.join("vibe.toml"),
    )
    .unwrap();
    assert!(
        read_cached_archive(settings.path(), &entry.content_sha256)
            .unwrap()
            .is_some()
    );
    let inventory = inspect_local_cache(settings.path()).unwrap();
    assert!(inventory.repositories[0].cached_packages[0].recoverable_from_store);
    assert_eq!(
        inventory.repositories[0].cached_packages[0].archive_bytes,
        0
    );
    prune_cache_entries(
        settings.path(),
        &CachePruneSelection {
            all: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(destination.join("vibe.toml").exists());
}
#[test]
fn registry_array_alias_binding_and_revalidation() {
    let (settings, snapshot, _) = fixture();
    let registry = format!(
        "[[registry]]\nname = \"live-name\"\n[registry.spot]\nrepo_id = \"{}\"\n",
        snapshot.repo_id
    );
    std::fs::write(settings.path().join("registry.toml"), registry).unwrap();
    assert_eq!(
        load_mirror_snapshot(settings.path(), "live-name")
            .unwrap()
            .repo_id,
        snapshot.repo_id
    );
    let inventory = inspect_local_cache(settings.path()).unwrap();
    assert_eq!(inventory.repositories[0].repo_alias, "live-name");
    std::fs::write(
        settings.path().join("registry.toml"),
        "[[registry]]\nname = \"different\"\n",
    )
    .unwrap();
    assert!(
        prune_cache_entries_checked(
            settings.path(),
            &CachePruneSelection {
                repos: vec!["live-name".into()],
                ..Default::default()
            },
            &inventory.fingerprint
        )
        .is_err()
    );
    assert!(load_mirror_snapshot(settings.path(), "old").is_ok());
}
#[cfg(unix)]
#[test]
fn symlink_cache_rejected_without_touching_target() {
    let settings = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(settings.path().join("tg/cache/account/peer")).unwrap();
    std::fs::write(outside.path().join("keep"), b"keep").unwrap();
    std::os::unix::fs::symlink(
        outside.path(),
        settings.path().join("tg/cache/account/peer/linked"),
    )
    .unwrap();
    assert!(inspect_local_cache(settings.path()).is_err());
    assert!(
        prune_cache_entries(
            settings.path(),
            &CachePruneSelection {
                all: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(outside.path().join("keep").exists());
}

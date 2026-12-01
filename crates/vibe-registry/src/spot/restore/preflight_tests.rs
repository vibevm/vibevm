//! Local-only source pinning and partial-recovery verification.
use super::super::*;
use super::Fixture;

#[test]
fn displayed_snapshot_identity_and_generation_must_match() {
    let f = Fixture::new(RestoreMode::Plain);
    f.warm();
    let snapshot = cache_ops::load_mirror_snapshot(f.home.path(), "source").unwrap();
    let req = f.request(RestoreMode::Plain);
    let registry = f.home.path().join("registry.toml");
    f.clear_calls();
    assert!(
        prepare_bound_restore_from_cache(
            f.home.path(),
            &registry,
            &req,
            Some(("different-repo", snapshot.generation))
        )
        .is_err()
    );
    assert!(
        prepare_bound_restore_from_cache(
            f.home.path(),
            &registry,
            &req,
            Some((&snapshot.repo_id, snapshot.generation + 1))
        )
        .is_err()
    );
    assert!(
        prepare_bound_restore_from_cache(
            f.home.path(),
            &registry,
            &req,
            Some((&snapshot.repo_id, snapshot.generation))
        )
        .is_ok()
    );
    f.assert_no_remote_writes();
}

#[test]
fn missing_packages_require_explicit_partial_recovery() {
    let f = Fixture::new(RestoreMode::Plain);
    f.warm();
    let snapshot = cache_ops::load_mirror_snapshot(f.home.path(), "source").unwrap();
    let digest = &snapshot.entries[0].content_sha256;
    std::fs::remove_file(
        f.home
            .path()
            .join("tg/cache/mirrors/blobs")
            .join(format!("{digest}.tar.gz")),
    )
    .unwrap();
    // Remove legacy account blobs too, so no alternate verified archive is available.
    f.accounts
        .forget_local("account-a", Some("account-b"), &[])
        .unwrap();
    let registry = f.home.path().join("registry.toml");
    let mut req = f.request(RestoreMode::Plain);
    f.clear_calls();
    assert!(
        restore_repo_from_cache(f.home.path(), &registry, &req, false, f.transport.as_ref())
            .is_err()
    );
    f.assert_no_remote_writes();
    req.allow_partial = true;
    let result =
        restore_repo_from_cache(f.home.path(), &registry, &req, false, f.transport.as_ref())
            .unwrap();
    assert_eq!(result.restored_count, 2);
    assert_eq!(result.skipped_missing.len(), 1);
}

#[test]
fn matching_archive_byte_digest_cannot_hide_wrong_tree_or_corrupt_cover() {
    let f = Fixture::new(RestoreMode::Plain);
    f.warm();
    let snapshot = cache_ops::load_mirror_snapshot(f.home.path(), "source").unwrap();
    let digest = &snapshot.entries[0].content_sha256;
    let root = f.home.path().join("tg/cache/mirrors/blobs");
    let (wrong_archive, _) = wire::pack_package_dir(f._packages[1].path()).unwrap();
    std::fs::write(root.join(format!("{digest}.tar.gz")), &wrong_archive).unwrap();
    std::fs::write(
        root.join(format!("{digest}.sha256")),
        wire::raw::digest(&wrong_archive),
    )
    .unwrap();
    let req = f.request(RestoreMode::Plain);
    let registry = f.home.path().join("registry.toml");
    f.clear_calls();
    assert!(
        restore_repo_from_cache(f.home.path(), &registry, &req, false, f.transport.as_ref())
            .is_err()
    );
    f.assert_no_remote_writes();
    let (archive, _) = wire::pack_package_dir(f._packages[0].path()).unwrap();
    cache_ops::store_cached_archive(f.home.path(), digest, &archive).unwrap();
    cache_ops::store_cached_cover(f.home.path(), digest, b"corrupt image").unwrap();
    assert!(
        restore_repo_from_cache(f.home.path(), &registry, &req, false, f.transport.as_ref())
            .is_err()
    );
    f.assert_no_remote_writes();
}

//! Integration tests for `vibe-reflink` across linking modes, volume detection,
//! capability caching, symlink-escape guards, and live Linux XFS / ext4 filesystems.

use std::fs;
use std::path::Path;
use std::str::FromStr;

#[cfg(unix)]
use vibe_reflink::ensure_path_within_root;
use vibe_reflink::{
    CapabilityCache, CopyStats, LinkError, LinkMode, LinkOptions, VolumeId, create_dir_junction,
    link_file, link_tree, same_volume, volume_id,
};

#[test]
fn link_mode_parse_display_and_serde_round_trip() {
    let cases = [
        (LinkMode::Auto, "auto"),
        (LinkMode::Reflink, "reflink"),
        (LinkMode::Hardlink, "hardlink"),
        (LinkMode::Copy, "copy"),
        (LinkMode::Symlink, "symlink"),
    ];

    assert_eq!(LinkMode::default(), LinkMode::Auto);

    for (mode, expected) in cases {
        assert_eq!(mode.as_str(), expected);
        assert_eq!(mode.to_string(), expected);
        assert_eq!(LinkMode::from_str(expected).unwrap(), mode);
        assert_eq!(
            LinkMode::from_str(&format!("  {}  ", expected.to_uppercase())).unwrap(),
            mode
        );

        let json = serde_json::to_string(&mode).unwrap();
        assert_eq!(json, format!("\"{expected}\""));
        let decoded: LinkMode = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, mode);
    }

    let err = LinkMode::from_str("unknown-strategy").unwrap_err();
    assert!(matches!(err, LinkError::InvalidLinkMode { .. }));
}

#[test]
fn volume_id_and_same_volume_work_for_existing_and_future_paths() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("exists.txt");
    fs::write(&existing, b"data").unwrap();
    let future = dir.path().join("deep/not/created/yet.txt");

    let v1 = volume_id(&existing).unwrap();
    let v2 = volume_id(&future).unwrap();
    assert_eq!(v1, v2);
    assert!(same_volume(&existing, &future).unwrap());
    assert_eq!(VolumeId::from_raw(v1.raw()), v1);
}

#[test]
fn capability_cache_records_and_short_circuits() {
    let cache = CapabilityCache::new();
    assert!(cache.is_empty());
    assert_eq!(cache.len(), 0);

    let a = VolumeId::from_raw(11);
    let b = VolumeId::from_raw(22);
    assert_eq!(cache.get(a, b), None);

    cache.record(a, b, false);
    assert_eq!(cache.get(a, b), Some(false));
    assert_eq!(cache.len(), 1);
    assert!(!cache.is_empty());

    cache.record(a, b, true);
    assert_eq!(cache.get(a, b), Some(true));
    assert_eq!(cache.len(), 1);

    cache.clear();
    assert!(cache.is_empty());

    // Pre-seeding `(vol, vol) -> false` short-circuits strict Reflink without cloning.
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src.bin");
    let dst = dir.path().join("dst.bin");
    fs::write(&src, b"short-circuit").unwrap();
    let vol = volume_id(&src).unwrap();
    cache.record(vol, vol, false);

    let err = link_file(
        &src,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Reflink),
        &cache,
    )
    .unwrap_err();
    assert!(matches!(err, LinkError::ReflinkUnsupported { .. }));
    assert!(!dst.exists());
}

#[test]
fn copy_mode_and_overwrite_semantics() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src.txt");
    let dst = dir.path().join("dst.txt");
    fs::write(&src, b"original").unwrap();

    let cache = CapabilityCache::new();
    let stats = link_file(
        &src,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Copy),
        &cache,
    )
    .unwrap();
    assert_eq!(
        stats,
        CopyStats {
            files: 1,
            bytes: 8,
            copied_files: 1,
            ..CopyStats::default()
        }
    );
    assert_eq!(fs::read(&dst).unwrap(), b"original");

    // Without force_overwrite, existing destination fails.
    let err = link_file(
        &src,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Copy),
        &cache,
    )
    .unwrap_err();
    assert!(matches!(err, LinkError::DestinationExists { .. }));

    // With force_overwrite, destination is replaced cleanly.
    fs::write(&src, b"updated-content").unwrap();
    let stats2 = link_file(
        &src,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Copy).with_force_overwrite(true),
        &cache,
    )
    .unwrap();
    assert_eq!(stats2.bytes, 15);
    assert_eq!(fs::read(&dst).unwrap(), b"updated-content");
}

#[test]
fn hardlink_mode_shares_inode_and_protects_readonly_source() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("cas-object.bin");
    let dst = dir.path().join("linked.bin");
    fs::write(&src, b"shared-payload").unwrap();

    let cache = CapabilityCache::new();
    let mut opts = LinkOptions::with_link_mode(LinkMode::Hardlink);
    opts.readonly_hardlink_source = true;

    let stats = link_file(&src, &dst, opts, &cache).unwrap();
    assert_eq!(stats.files, 1);
    assert_eq!(stats.hardlinked_files, 1);
    assert_eq!(fs::read(&dst).unwrap(), b"shared-payload");
    assert!(fs::symlink_metadata(&src).unwrap().permissions().readonly());

    // Force-overwriting `dst` with Copy unlinks `dst` first and never mutates `src`.
    let src2 = dir.path().join("replacement.bin");
    fs::write(&src2, b"independent").unwrap();
    link_file(
        &src2,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Copy).with_force_overwrite(true),
        &cache,
    )
    .unwrap();
    assert_eq!(fs::read(&dst).unwrap(), b"independent");
    assert_eq!(fs::read(&src).unwrap(), b"shared-payload");

    // Restore write permission for clean teardown on Windows/Unix.
    let mut perms = fs::symlink_metadata(&src).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&src, perms).unwrap();
}

#[test]
fn symlink_mode_and_create_dir_junction() {
    let dir = tempfile::tempdir().unwrap();
    let cache = CapabilityCache::new();

    // File symlink
    let src_file = dir.path().join("file.txt");
    let dst_file = dir.path().join("file.link");
    fs::write(&src_file, b"via-symlink").unwrap();
    let f_stats = link_file(
        &src_file,
        &dst_file,
        LinkOptions::with_link_mode(LinkMode::Symlink),
        &cache,
    )
    .unwrap();
    assert_eq!(f_stats.symlinked_entries, 1);
    assert!(
        fs::symlink_metadata(&dst_file)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&dst_file).unwrap(), b"via-symlink");

    // Directory link via link_tree(LinkMode::Symlink)
    let src_dir = dir.path().join("dir-src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("inner.txt"), b"inside-dir").unwrap();
    let dst_dir = dir.path().join("dir-link");
    let d_stats = link_tree(
        &src_dir,
        &dst_dir,
        LinkOptions::with_link_mode(LinkMode::Symlink),
        &cache,
    )
    .unwrap();
    assert_eq!(d_stats.symlinked_entries, 1);
    assert!(
        fs::symlink_metadata(&dst_dir)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(dst_dir.join("inner.txt")).unwrap(), b"inside-dir");

    // Direct create_dir_junction rejects relative targets and existing links.
    let rel_err =
        create_dir_junction(&dir.path().join("bad"), Path::new("relative/dir")).unwrap_err();
    assert!(matches!(rel_err, LinkError::InvalidTarget { .. }));

    let dup_err = create_dir_junction(&dst_dir, &src_dir).unwrap_err();
    assert!(matches!(dup_err, LinkError::DestinationExists { .. }));
}

#[test]
fn vanished_source_tolerance() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("vanished.txt");
    let dst = dir.path().join("out.txt");
    let cache = CapabilityCache::new();

    // Default (tolerate_vanished = false) returns Io error.
    let err = link_file(&missing, &dst, LinkOptions::default(), &cache).unwrap_err();
    assert!(matches!(err, LinkError::Io { .. }));

    // With tolerate_vanished = true, missing file is skipped cleanly.
    let stats = link_file(
        &missing,
        &dst,
        LinkOptions::default().with_tolerate_vanished(true),
        &cache,
    )
    .unwrap();
    assert_eq!(stats.skipped, 1);
    assert_eq!(stats.files, 0);
}

#[cfg(unix)]
#[test]
fn tree_preserves_readonly_dir_perms_and_internal_symlinks() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let ro_dir = src.join("ro_dir");
    let nested_ro = ro_dir.join("nested_ro");
    fs::create_dir_all(&nested_ro).unwrap();
    fs::write(nested_ro.join("secret.txt"), b"immutable").unwrap();
    std::os::unix::fs::symlink("secret.txt", nested_ro.join("rel.link")).unwrap();
    std::os::unix::fs::symlink("does-not-exist", nested_ro.join("dangling.link")).unwrap();

    // Lock both nested and parent directories to 0o555 (r-xr-xr-x).
    fs::set_permissions(&nested_ro, fs::Permissions::from_mode(0o555)).unwrap();
    fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();

    let dst = dir.path().join("dst");
    let cache = CapabilityCache::new();
    let stats = link_tree(
        &src,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Copy),
        &cache,
    )
    .unwrap();

    assert_eq!(stats.files, 1);
    assert_eq!(stats.copied_files, 1);
    assert_eq!(stats.symlinked_entries, 2);

    let dst_ro = dst.join("ro_dir");
    let dst_nested = dst_ro.join("nested_ro");
    assert_eq!(
        fs::read(dst_nested.join("secret.txt")).unwrap(),
        b"immutable"
    );
    assert_eq!(
        fs::read_link(dst_nested.join("rel.link")).unwrap(),
        Path::new("secret.txt")
    );
    assert_eq!(
        fs::read_link(dst_nested.join("dangling.link")).unwrap(),
        Path::new("does-not-exist")
    );
    assert_eq!(
        fs::symlink_metadata(&dst_ro).unwrap().permissions().mode() & 0o777,
        0o555
    );
    assert_eq!(
        fs::symlink_metadata(&dst_nested)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o555
    );

    // Restore write perms so TempDir::drop can remove everything cleanly.
    for p in [&ro_dir, &nested_ro, &dst_ro, &dst_nested] {
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn symlink_escape_guard_refuses_escape_and_blocks_link_tree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&outside).unwrap();

    // Direct lexical parent traversal escape.
    let err = ensure_path_within_root(&root, &root.join("a/../../outside/pwn.txt")).unwrap_err();
    assert!(matches!(err, LinkError::PathEscape { .. }));

    // Existing intermediate symlink pointing outside root.
    let escape_link = root.join("escape_dir");
    std::os::unix::fs::symlink(&outside, &escape_link).unwrap();
    let err = ensure_path_within_root(&root, &escape_link.join("pwn.txt")).unwrap_err();
    assert!(matches!(err, LinkError::PathEscape { .. }));

    // Dangling symlink pointing outside root.
    let dangling_escape = root.join("dangling_escape");
    std::os::unix::fs::symlink(dir.path().join("nonexistent_outside"), &dangling_escape).unwrap();
    let err = ensure_path_within_root(&root, &dangling_escape.join("pwn.txt")).unwrap_err();
    assert!(matches!(err, LinkError::PathEscape { .. }));

    // link_tree refuses to traverse a pre-existing escape symlink inside destination root.
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("escape_dir")).unwrap();
    fs::write(src.join("escape_dir/payload.txt"), b"should-not-escape").unwrap();

    let cache = CapabilityCache::new();
    let tree_err = link_tree(
        &src,
        &root,
        LinkOptions::with_link_mode(LinkMode::Copy),
        &cache,
    )
    .unwrap_err();
    assert!(matches!(tree_err, LinkError::PathEscape { .. }));
    assert!(!outside.join("payload.txt").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn linux_live_xfs_reflink_cow_isolation_and_mtime() {
    let base = Path::new("/data/git/vibevm/target/vibe-reflink-test-xfs");
    if fs::create_dir_all(base).is_err() {
        return;
    }
    let tmp = tempfile::TempDir::new_in(base).unwrap();
    let src = tmp.path().join("src.bin");
    let dst_strict = tmp.path().join("dst-strict.bin");
    let dst_auto = tmp.path().join("dst-auto.bin");

    let payload = vec![0xABu8; 256 * 1024];
    fs::write(&src, &payload).unwrap();
    let src_mtime = fs::metadata(&src).unwrap().modified().unwrap();

    let cache = CapabilityCache::new();

    // Strict LinkMode::Reflink succeeds on XFS reflink=1.
    let strict_stats = link_file(
        &src,
        &dst_strict,
        LinkOptions::with_link_mode(LinkMode::Reflink),
        &cache,
    )
    .unwrap();
    assert_eq!(strict_stats.files, 1);
    assert_eq!(strict_stats.reflinked_files, 1);
    assert_eq!(strict_stats.copied_files, 0);
    assert_eq!(fs::read(&dst_strict).unwrap(), payload);
    assert_eq!(
        fs::metadata(&dst_strict).unwrap().modified().unwrap(),
        src_mtime
    );

    let vol = volume_id(&src).unwrap();
    assert_eq!(cache.get(vol, vol), Some(true));

    // LinkMode::Auto also uses reflink.
    let auto_stats = link_file(
        &src,
        &dst_auto,
        LinkOptions::with_link_mode(LinkMode::Auto),
        &cache,
    )
    .unwrap();
    assert_eq!(auto_stats.reflinked_files, 1);
    assert_eq!(auto_stats.copied_files, 0);

    // Mutating the reflinked destination must NOT alter the source (true CoW isolation).
    fs::write(&dst_strict, b"mutated-cow-block").unwrap();
    assert_eq!(fs::read(&dst_strict).unwrap(), b"mutated-cow-block");
    assert_eq!(fs::read(&src).unwrap(), payload);
}

#[cfg(target_os = "linux")]
#[test]
fn linux_live_ext4_fallback_and_strict_reflink_error_and_cross_volume() {
    let ext4_base = Path::new("/home/olegchir/.cache/vibe-reflink-test-ext4");
    if fs::create_dir_all(ext4_base).is_err() {
        return;
    }
    let ext4_tmp = match tempfile::TempDir::new_in(ext4_base) {
        Ok(t) => t,
        Err(_) => return,
    };

    let src = ext4_tmp.path().join("src.bin");
    let dst_auto = ext4_tmp.path().join("dst-auto.bin");
    let dst_strict = ext4_tmp.path().join("dst-strict.bin");
    fs::write(&src, b"ext4-payload").unwrap();

    let cache = CapabilityCache::new();

    // On ext4, LinkMode::Auto falls back cleanly to copied_files == 1.
    let auto_stats = link_file(
        &src,
        &dst_auto,
        LinkOptions::with_link_mode(LinkMode::Auto),
        &cache,
    )
    .unwrap();
    assert_eq!(auto_stats.files, 1);
    assert_eq!(auto_stats.reflinked_files, 0);
    assert_eq!(auto_stats.copied_files, 1);
    assert_eq!(fs::read(&dst_auto).unwrap(), b"ext4-payload");

    let ext4_vol = volume_id(&src).unwrap();
    assert_eq!(cache.get(ext4_vol, ext4_vol), Some(false));

    // Strict LinkMode::Reflink fails with ReflinkUnsupported on ext4.
    let fresh_cache = CapabilityCache::new();
    let err = link_file(
        &src,
        &dst_strict,
        LinkOptions::with_link_mode(LinkMode::Reflink),
        &fresh_cache,
    )
    .unwrap_err();
    assert!(matches!(err, LinkError::ReflinkUnsupported { .. }));
    assert!(!dst_strict.exists());

    // Cross-volume test between XFS (/data/git/vibevm/target -> /fast) and ext4 (/home/olegchir/.cache).
    let xfs_base = Path::new("/data/git/vibevm/target/vibe-reflink-test-xfs");
    if fs::create_dir_all(xfs_base).is_ok()
        && let Ok(xfs_tmp) = tempfile::TempDir::new_in(xfs_base)
        && !same_volume(xfs_tmp.path(), ext4_tmp.path()).unwrap_or(true)
    {
        let xfs_src = xfs_tmp.path().join("cross-src.bin");
        fs::write(&xfs_src, b"cross-volume").unwrap();

        let cross_hardlink = ext4_tmp.path().join("cross-hl.bin");
        let hl_err = link_file(
            &xfs_src,
            &cross_hardlink,
            LinkOptions::with_link_mode(LinkMode::Hardlink),
            &fresh_cache,
        )
        .unwrap_err();
        assert!(matches!(hl_err, LinkError::CrossVolume { .. }));

        let cross_auto = ext4_tmp.path().join("cross-auto.bin");
        let cross_stats = link_file(
            &xfs_src,
            &cross_auto,
            LinkOptions::with_link_mode(LinkMode::Auto),
            &fresh_cache,
        )
        .unwrap();
        assert_eq!(cross_stats.copied_files, 1);
        assert_eq!(cross_stats.reflinked_files, 0);
        assert_eq!(fs::read(&cross_auto).unwrap(), b"cross-volume");
    }
}

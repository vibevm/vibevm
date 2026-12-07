//! Observable tree operations: exact vs opaque counts and no-follow semantics.

use std::{fs, num::NonZeroUsize, sync::Mutex};
use vibe_reflink::{
    CapabilityCache, CopyProgress, LinkMode, LinkOptions, ProgressSink, TreeCoverage, TreeRun,
    create_dir_junction, is_symlink_or_junction, link_tree_with, volume_id,
};

#[derive(Default)]
struct Log(Mutex<Vec<CopyProgress>>);
impl ProgressSink for Log {
    fn update(&self, p: CopyProgress) {
        self.0.lock().unwrap().push(p);
    }
}

#[test]
fn existing_tree_counts_only_actual_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir_all(src.join("nested")).unwrap();
    for i in 0..40 {
        fs::write(src.join("nested").join(i.to_string()), [i; 11]).unwrap();
    }
    let cache = CapabilityCache::default();
    let vol = volume_id(&src).unwrap();
    cache.record(vol, vol, false);
    for (mode, n) in [
        (LinkMode::Copy, 1),
        (LinkMode::Auto, 3),
        (LinkMode::Hardlink, 2),
    ] {
        let dst = tmp.path().join(mode.as_str());
        fs::create_dir(&dst).unwrap();
        fs::write(dst.join("keep"), b"unrelated").unwrap();
        let log = Log::default();
        let run = TreeRun {
            concurrency: NonZeroUsize::new(n).unwrap(),
            progress: Some(&log),
            ..TreeRun::default()
        };
        let result =
            link_tree_with(&src, &dst, LinkOptions::with_link_mode(mode), &cache, &run).unwrap();
        assert_eq!(result.coverage, TreeCoverage::Complete);
        let materialized = walkdir::WalkDir::new(dst.join("nested"))
            .into_iter()
            .map(Result::unwrap)
            .filter(|e| e.file_type().is_file())
            .count();
        assert_eq!(result.known.files, materialized as u64);
        assert_eq!(fs::read(dst.join("keep")).unwrap(), b"unrelated");
        for i in 0..40 {
            assert_eq!(
                fs::read(dst.join("nested").join(i.to_string())).unwrap(),
                [i; 11]
            );
        }
        let snapshots = log.0.into_inner().unwrap();
        let p = snapshots.last().unwrap();
        assert_eq!(
            (p.files_done, p.files_discovered, p.files_total),
            (40, 40, Some(40))
        );
        assert_eq!((p.logical_bytes_done, p.bytes_total), (440, Some(440)));
        assert_eq!(
            p.copied_bytes_written,
            if mode == LinkMode::Hardlink { 0 } else { 440 }
        );
        assert_eq!(p.copied_files, result.known.copied_files);
        for pair in snapshots.windows(2) {
            assert!(pair[0].files_done <= pair[1].files_done);
            assert!(pair[0].copied_bytes_written <= pair[1].copied_bytes_written);
        }
    }
}

#[test]
fn strict_failure_has_final_snapshot_and_no_byte_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::write(&src, b"payload").unwrap();
    let dst = tmp.path().join("dst");
    let cache = CapabilityCache::default();
    let vol = volume_id(&src).unwrap();
    cache.record(vol, vol, false);
    let log = Log::default();
    let run = TreeRun {
        progress: Some(&log),
        ..TreeRun::default()
    };
    assert!(matches!(
        link_tree_with(
            &src,
            &dst,
            LinkOptions::with_link_mode(LinkMode::Reflink),
            &cache,
            &run
        ),
        Err(vibe_reflink::LinkError::ReflinkUnsupported { .. })
    ));
    assert!(!dst.exists());
    let snapshots = log.0.into_inner().unwrap();
    let p = snapshots.last().unwrap();
    assert_eq!(
        (p.files_done, p.copied_bytes_written, p.files_total),
        (0, 0, None)
    );
}

#[test]
fn opaque_root_is_not_traversed_and_overwrite_leaves_referent_intact() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real");
    fs::create_dir(&real).unwrap();
    let sentinel = real.join("keep");
    fs::write(&sentinel, b"untouched").unwrap();
    let link = tmp.path().join("link");
    create_dir_junction(&link, &real).unwrap();
    assert!(is_symlink_or_junction(
        &fs::symlink_metadata(&link).unwrap()
    ));
    assert!(!is_symlink_or_junction(
        &fs::symlink_metadata(&real).unwrap()
    ));
    assert!(!is_symlink_or_junction(
        &fs::symlink_metadata(&sentinel).unwrap()
    ));
    #[cfg(unix)]
    {
        let dst = tmp.path().join("copy-link");
        let out = link_tree_with(
            &link,
            &dst,
            LinkOptions::default(),
            &CapabilityCache::default(),
            &TreeRun::default(),
        )
        .unwrap();
        assert_eq!(
            (
                out.known.files,
                out.known.symlinked_entries,
                out.cloned_trees
            ),
            (0, 1, 0)
        );
        assert_eq!(fs::read_link(dst).unwrap(), real);
    }
    let src = tmp.path().join("src");
    fs::write(&src, b"new").unwrap();
    vibe_reflink::link_file(
        &src,
        &link,
        LinkOptions::with_link_mode(LinkMode::Copy).with_force_overwrite(true),
        &CapabilityCache::default(),
    )
    .unwrap();
    assert_eq!(fs::read(sentinel).unwrap(), b"untouched");
    assert_eq!(fs::read(link).unwrap(), b"new");
}

#[test]
fn overlapping_tree_is_rejected_before_root_creation() {
    let tmp = tempfile::tempdir().unwrap();
    let dst = tmp.path().join("sub/out");
    assert!(
        link_tree_with(
            tmp.path(),
            &dst,
            LinkOptions::default(),
            &CapabilityCache::default(),
            &TreeRun::default()
        )
        .is_err()
    );
    assert!(!tmp.path().join("sub").exists());
}

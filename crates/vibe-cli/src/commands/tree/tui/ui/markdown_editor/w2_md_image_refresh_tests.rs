use super::*;
use std::time::{Duration, Instant};

const PNG_RED: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1,
    1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const PNG_GREEN: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 96, 248, 207, 0, 0, 2, 2,
    1, 0, 123, 9, 129, 120, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn same_path_image_revalidation_tracks_disk_change_delete_recreate_and_rate_limit() {
    let dir = tempfile::tempdir().unwrap();
    let img = dir.path().join("pic.png");
    std::fs::write(&img, PNG_RED).unwrap();

    let mut cache = ImageCache::default();
    cache.refresh(Some(dir.path()), &["![a](pic.png)".to_owned()]);
    let red_pixels = cache
        .lookup("pic.png")
        .and_then(|e| e.preview.as_ref())
        .expect("initial red preview")
        .pixels
        .clone();

    // Unchanged file must not report a change.
    assert!(!cache.revalidate_now());

    // Overwrite same path with equal-length different PNG.
    std::fs::write(&img, PNG_GREEN).unwrap();
    assert!(cache.revalidate_now(), "same-size byte change must reload");
    let green_pixels = cache
        .lookup("pic.png")
        .and_then(|e| e.preview.as_ref())
        .expect("updated green preview")
        .pixels
        .clone();
    assert_ne!(red_pixels, green_pixels);
    assert!(
        !cache.revalidate_now(),
        "second check without edit is a no-op"
    );

    // Delete -> unavailable -> recreate -> valid again.
    std::fs::remove_file(&img).unwrap();
    assert!(cache.revalidate_now(), "deleted image must invalidate");
    assert!(cache.lookup("pic.png").unwrap().preview.is_none());
    assert!(
        !cache.revalidate_now(),
        "unchanged missing image is a no-op"
    );

    std::fs::write(&img, PNG_RED).unwrap();
    assert!(cache.revalidate_now(), "recreated image must reload");
    assert_eq!(
        cache
            .lookup("pic.png")
            .unwrap()
            .preview
            .as_ref()
            .unwrap()
            .pixels,
        red_pixels
    );

    // Rate-limited idle revalidation skips checks before interval elapses.
    let now = Instant::now();
    std::fs::write(&img, PNG_GREEN).unwrap();
    assert!(cache.revalidate_due(now, Duration::from_secs(2)));
    std::fs::write(&img, PNG_RED).unwrap();
    assert!(
        !cache.revalidate_due(now + Duration::from_millis(200), Duration::from_secs(2)),
        "revalidation inside interval must be skipped"
    );
    assert!(
        cache.revalidate_due(now + Duration::from_secs(3), Duration::from_secs(2)),
        "revalidation after interval must detect change"
    );
}

#[cfg(unix)]
#[test]
fn same_path_image_revalidation_rejects_symlink_swap_via_safefs() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("outside.png");
    std::fs::write(&target, PNG_GREEN).unwrap();
    let img = dir.path().join("pic.png");
    std::fs::write(&img, PNG_RED).unwrap();

    let mut cache = ImageCache::default();
    cache.refresh(Some(dir.path()), &["![a](pic.png)".to_owned()]);
    assert!(cache.lookup("pic.png").unwrap().preview.is_some());

    std::fs::remove_file(&img).unwrap();
    symlink(&target, &img).unwrap();
    assert!(
        cache.revalidate_now(),
        "symlink swap must invalidate cached preview"
    );
    assert!(
        cache.lookup("pic.png").unwrap().preview.is_none(),
        "vibe_safefs must reject symlink target"
    );
}

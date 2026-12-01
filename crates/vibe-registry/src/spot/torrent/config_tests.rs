use super::*;

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

fn entry(store: &TorrentStore, bytes: &[u8]) -> TorrentCatalogEntry {
    TorrentCatalogEntry {
        info_hash: HASH.into(),
        name: "opaque.vbsp".into(),
        repo_name: None,
        repo_id: Some("repo".into()),
        package_coord: None,
        encrypted: true,
        payload_sha256: digest(bytes),
        content_sha256: Some("a".repeat(64)),
        total_bytes: bytes.len() as u64,
        trackers: vec!["http://127.0.0.1/announce".into()],
        magnet_uri: format!("magnet:?xt=urn:btih:{HASH}"),
        torrent_file_path: store.metainfo_path(HASH).unwrap(),
        payload_dir: store.payload_dir(HASH).unwrap(),
        payload_filename: "opaque.vbsp".into(),
        paused: false,
        role: TorrentRole::Seed,
        created_at_unix: 1,
    }
}

#[test]
fn settings_defaults_and_catalog_survive_reopen() {
    let settings = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(settings.path()).unwrap();
    let defaults = store.load_settings().unwrap();
    assert!(defaults.dht_enabled && defaults.utp_enabled && defaults.keep_seeding_after_download);
    assert!(!defaults.upnp_enabled);
    assert_eq!(defaults.download_timeout_secs, 120);
    let mut changed = defaults;
    changed.listen_port = Some(6881);
    changed
        .default_trackers
        .push("udp://127.0.0.1:6969/announce".into());
    store.save_settings(&changed).unwrap();
    let bytes = b"verified ciphertext";
    let e = entry(&store, bytes);
    store
        .save_verified_payload(HASH, &e.payload_filename, bytes, &e.payload_sha256)
        .unwrap();
    store.save_metainfo(HASH, b"metainfo").unwrap();
    store.upsert_entry(e.clone()).unwrap();
    assert_eq!(store.list_entries().unwrap(), vec![e]);
    store.set_paused(HASH, true).unwrap();
    let reopened = TorrentStore::open(settings.path()).unwrap();
    assert_eq!(reopened.load_settings().unwrap(), changed);
    assert!(reopened.get_entry(HASH).unwrap().unwrap().paused);
    assert_eq!(
        reopened
            .cached_payload(HASH, &digest(bytes))
            .unwrap()
            .unwrap(),
        bytes
    );
    assert_eq!(reopened.read_metainfo(HASH).unwrap().unwrap(), b"metainfo");
    assert!(
        reopened
            .cached_payload(HASH, &"0".repeat(64))
            .unwrap()
            .is_none()
    );
    std::fs::write(
        reopened.payload_dir(HASH).unwrap().join("opaque.vbsp"),
        b"corrupt",
    )
    .unwrap();
    assert!(
        reopened
            .cached_payload(HASH, &digest(bytes))
            .unwrap()
            .is_none()
    );
}

#[test]
fn deletion_is_confined_and_keep_files_is_respected() {
    let settings = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(settings.path()).unwrap();
    let bytes = b"archive";
    let e = entry(&store, bytes);
    let payload = store
        .save_verified_payload(HASH, &e.payload_filename, bytes, &e.payload_sha256)
        .unwrap();
    let metainfo = store.save_metainfo(HASH, b"metainfo").unwrap();
    store.upsert_entry(e.clone()).unwrap();
    assert!(store.remove_entry(HASH, false).unwrap());
    assert!(payload.exists() && metainfo.exists());
    store.upsert_entry(e).unwrap();
    let unrelated = store.root().join("unrelated");
    std::fs::write(&unrelated, b"untouched").unwrap();
    assert!(store.remove_entry(HASH, true).unwrap());
    assert!(!payload.exists() && !metainfo.exists());
    assert!(unrelated.exists());
    assert!(store.list_entries().unwrap().is_empty());
    assert!(!store.remove_entry(HASH, true).unwrap());
    assert!(store.remove_entry("../../outside", true).is_err());
}

#[test]
fn rejects_forged_catalog_paths_and_unverified_bytes() {
    let settings = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(settings.path()).unwrap();
    let mut e = entry(&store, b"archive");
    e.payload_dir = outside.path().to_path_buf();
    assert!(store.upsert_entry(e.clone()).is_err());
    std::fs::write(
        store.root().join("catalog.json"),
        serde_json::to_vec(&vec![e]).unwrap(),
    )
    .unwrap();
    assert!(store.remove_entry(HASH, true).is_err());
    assert!(
        store
            .save_verified_payload(HASH, "archive", b"wrong", &digest(b"expected"))
            .is_err()
    );
    assert!(
        store
            .save_verified_payload(HASH, "../escape", b"archive", &digest(b"archive"))
            .is_err()
    );
    assert!(
        store
            .save_metainfo("A".repeat(40).as_str(), b"metainfo")
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn symlinks_are_refused_for_reads_writes_and_deletes() {
    use std::os::unix::fs::symlink;
    let settings = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(settings.path()).unwrap();
    let bytes = b"archive";
    let e = entry(&store, bytes);
    let victim = outside.path().join("opaque.vbsp");
    std::fs::write(&victim, bytes).unwrap();
    std::fs::create_dir(store.root().join("seeds")).unwrap();
    symlink(outside.path(), store.payload_dir(HASH).unwrap()).unwrap();
    store.upsert_entry(e.clone()).unwrap();
    assert!(store.cached_payload(HASH, &e.payload_sha256).is_err());
    assert!(
        store
            .save_verified_payload(HASH, &e.payload_filename, bytes, &e.payload_sha256)
            .is_err()
    );
    assert!(store.remove_entry(HASH, true).is_err());
    assert_eq!(std::fs::read(victim).unwrap(), bytes);
    let linked_settings = tempfile::tempdir().unwrap();
    symlink(outside.path(), linked_settings.path().join("torrent")).unwrap();
    assert!(TorrentStore::open(linked_settings.path()).is_err());
}

#[cfg(unix)]
#[test]
fn symlink_catalog_settings_and_metainfo_are_refused() {
    use std::os::unix::fs::symlink;
    let settings = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(settings.path()).unwrap();
    let victim = outside.path().join("victim");
    std::fs::write(&victim, b"untouched").unwrap();
    for name in ["settings.toml", "catalog.json"] {
        symlink(&victim, store.root().join(name)).unwrap();
    }
    assert!(store.load_settings().is_err());
    assert!(store.save_settings(&TorrentSettings::default()).is_err());
    assert!(store.list_entries().is_err());
    std::fs::create_dir(store.root().join("metainfo")).unwrap();
    symlink(&victim, store.metainfo_path(HASH).unwrap()).unwrap();
    assert!(store.read_metainfo(HASH).is_err());
    assert!(store.save_metainfo(HASH, b"torrent").is_err());
    assert_eq!(std::fs::read(victim).unwrap(), b"untouched");
}

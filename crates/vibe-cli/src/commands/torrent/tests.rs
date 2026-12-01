use super::*;
use crate::cli::torrent::TorrentSeedArgs;
use sha2::{Digest, Sha256};
use vibe_registry::spot::torrent::{
    config::TorrentCatalogEntry, metainfo::create_single_file_torrent,
};

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";
fn context(json: bool) -> output::Context {
    output::Context::from_flags(false, json, None, false, crate::cli::AgentModeArg::Auto)
}
fn invoke(root: &Path, command: TorrentSubcommand, json: bool) -> Result<()> {
    run_at(&context(json), TorrentArgs { command }, false, root)
}
fn entry(store: &TorrentStore) -> TorrentCatalogEntry {
    TorrentCatalogEntry {
        info_hash: HASH.into(),
        name: "opaque.vbsp".into(),
        repo_name: Some("local".into()),
        repo_id: None,
        package_coord: Some("org.test/pkg@1.0.0".into()),
        encrypted: true,
        payload_sha256: format!("{:x}", Sha256::digest(b"data")),
        content_sha256: None,
        total_bytes: 4,
        trackers: vec![],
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
fn torrent_passive_commands_create_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("absent");
    for json in [true, false] {
        invoke(&root, TorrentSubcommand::Status, json).unwrap();
        invoke(&root, TorrentSubcommand::List, json).unwrap();
        invoke(&root, TorrentSubcommand::Settings(Default::default()), json).unwrap();
    }
    assert!(!root.exists());
    invoke(temp.path(), TorrentSubcommand::Status, true).unwrap();
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn torrent_settings_update_and_clear_atomically() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("new/settings");
    invoke(
        &root,
        TorrentSubcommand::Settings(TorrentSettingsArgs {
            dht: Some(false),
            utp: Some(false),
            upnp: Some(true),
            port: Some(4321),
            add_tracker: vec!["http://127.0.0.1:7070/announce".into()],
            keep_seeding: Some(false),
            timeout: Some(23),
            ..Default::default()
        }),
        true,
    )
    .unwrap();
    let settings = snapshot::load_snapshot(&root).unwrap().settings;
    assert!(!settings.dht_enabled && !settings.utp_enabled && settings.upnp_enabled);
    assert_eq!(settings.listen_port, Some(4321));
    assert_eq!(settings.default_trackers.len(), 1);
    assert!(!settings.keep_seeding_after_download);
    assert_eq!(settings.download_timeout_secs, 23);
    invoke(
        &root,
        TorrentSubcommand::Settings(TorrentSettingsArgs {
            auto_port: true,
            clear_trackers: true,
            ..Default::default()
        }),
        false,
    )
    .unwrap();
    let settings = snapshot::load_snapshot(&root).unwrap().settings;
    assert_eq!(settings.listen_port, None);
    assert!(settings.default_trackers.is_empty());
}

#[test]
fn torrent_invalid_settings_do_not_create_state() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("absent");
    for args in [
        TorrentSettingsArgs {
            add_tracker: vec!["file:///tmp/secret".into()],
            ..Default::default()
        },
        TorrentSettingsArgs {
            timeout: Some(0),
            ..Default::default()
        },
    ] {
        assert!(invoke(&root, TorrentSubcommand::Settings(args), true).is_err());
        assert!(!root.exists());
    }
}

#[test]
fn torrent_pause_resume_remove_json_and_human() {
    for json in [true, false] {
        for delete_data in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let store = TorrentStore::open(temp.path()).unwrap();
            let e = entry(&store);
            let payload = store
                .save_verified_payload(HASH, &e.payload_filename, b"data", &e.payload_sha256)
                .unwrap();
            store.save_metainfo(HASH, b"metadata").unwrap();
            store.upsert_entry(e).unwrap();
            invoke(temp.path(), TorrentSubcommand::List, json).unwrap();
            invoke(
                temp.path(),
                TorrentSubcommand::Pause {
                    infohash: HASH.into(),
                },
                json,
            )
            .unwrap();
            assert!(store.get_entry(HASH).unwrap().unwrap().paused);
            invoke(
                temp.path(),
                TorrentSubcommand::Resume {
                    infohash: HASH.into(),
                },
                json,
            )
            .unwrap();
            assert!(!store.get_entry(HASH).unwrap().unwrap().paused);
            invoke(
                temp.path(),
                TorrentSubcommand::Remove {
                    infohash: HASH.into(),
                    delete_data,
                },
                json,
            )
            .unwrap();
            assert!(store.get_entry(HASH).unwrap().is_none());
            assert_eq!(payload.exists(), !delete_data);
        }
    }
}

#[test]
fn torrent_stale_and_live_pid_records_are_distinguished() {
    let temp = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(temp.path()).unwrap();
    let project = Project::open(store.root()).unwrap();
    for (pid, identity, live) in [
        (u32::MAX, None, false),
        (
            std::process::id(),
            snapshot::process_identity(std::process::id()),
            true,
        ),
        (std::process::id(), Some("wrong-start-time".into()), false),
    ] {
        let record = snapshot::SeederRecord {
            pid,
            process_identity: identity,
            listen_addr: Some("127.0.0.1:4321".into()),
            seeded_count: 0,
            info_hashes: vec![],
        };
        project
            .write_atomic("seeder.json", &serde_json::to_vec(&record).unwrap())
            .unwrap();
        let state = snapshot::load_snapshot(temp.path()).unwrap();
        assert_eq!(state.seeder.running, live);
        assert_eq!(state.seeder.stale, !live);
    }
    project.write_atomic("seeder.json", b"broken").unwrap();
    assert!(snapshot::load_snapshot(temp.path()).unwrap().seeder.stale);
}

#[test]
fn torrent_seeder_singleton_and_loopback_shutdown() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("settings");
    let store = open_store(&root).unwrap();
    let project = Project::open(store.root()).unwrap();
    let lease = project.try_lock("seeder.lock").unwrap().unwrap();
    let ctx = context(true);
    assert!(
        seed::run(
            &ctx,
            &root,
            TorrentSeedArgs {
                loopback_only: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    drop(lease);
    let ready_path = temp.path().join("ready.json");
    let cancel = ctx.progress().cancellation().clone();
    let ready_check = ready_path.clone();
    let watcher = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while !ready_check.exists() && start.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        cancel.cancel();
        ready_check.exists()
    });
    seed::run(
        &ctx,
        &root,
        TorrentSeedArgs {
            loopback_only: true,
            ready_file: Some(ready_path.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(watcher.join().unwrap());
    let ready: serde_json::Value =
        serde_json::from_slice(&std::fs::read(ready_path).unwrap()).unwrap();
    assert!(
        ready["listen_addr"]
            .as_str()
            .unwrap()
            .starts_with("127.0.0.1:")
    );
    assert!(!store.root().join("seeder.json").exists());
    assert!(project.try_lock("seeder.lock").unwrap().is_some());
}

#[test]
fn torrent_offline_seed_does_not_create_state() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("absent");
    assert!(
        run_at(
            &context(true),
            TorrentArgs {
                command: TorrentSubcommand::Seed(Default::default())
            },
            true,
            &root
        )
        .is_err()
    );
    assert!(!root.exists());
}

#[test]
fn torrent_real_registered_payload_is_added_before_ready() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("settings");
    let store = open_store(&root).unwrap();
    let bytes = b"local-only torrent seed fixture";
    let source = temp.path().join("opaque.vbsp");
    std::fs::write(&source, bytes).unwrap();
    let created = create_single_file_torrent(&source, &[], None).unwrap();
    let hash = &created.info_hash_hex;
    let mut e = entry(&store);
    e.info_hash = hash.clone();
    e.total_bytes = bytes.len() as u64;
    e.payload_sha256 = format!("{:x}", Sha256::digest(bytes));
    e.payload_dir = store.payload_dir(hash).unwrap();
    e.torrent_file_path = store.metainfo_path(hash).unwrap();
    store
        .save_verified_payload(hash, &e.payload_filename, bytes, &e.payload_sha256)
        .unwrap();
    store.save_metainfo(hash, &created.torrent_bytes).unwrap();
    store.upsert_entry(e).unwrap();
    let ctx = context(true);
    let cancel = ctx.progress().cancellation().clone();
    let ready = temp.path().join("payload-ready.json");
    let poll = ready.clone();
    let watcher = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while !poll.exists() && start.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        cancel.cancel();
    });
    seed::run(
        &ctx,
        &root,
        TorrentSeedArgs {
            loopback_only: true,
            ready_file: Some(ready.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    watcher.join().unwrap();
    let result: serde_json::Value = serde_json::from_slice(&std::fs::read(ready).unwrap()).unwrap();
    assert_eq!(result["seeded"][0]["info_hash"], *hash);
    assert!(!store.root().join("seeder.json").exists());
}

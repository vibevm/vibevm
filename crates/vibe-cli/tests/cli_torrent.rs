//! Local-only torrent CLI lifecycle; no public tracker or peer is contacted.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};
use tempfile::TempDir;
use vibe_registry::spot::torrent::{
    config::{TorrentCatalogEntry, TorrentRole, TorrentStore},
    metainfo::create_single_file_torrent,
};

struct World(TempDir);
impl World {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vibe"));
        command
            .current_dir(self.0.path())
            .env("HOME", self.0.path())
            .env("VIBE_SETTINGS", self.0.path().join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("NO_COLOR", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        serde_json::from_str(&self.ok(&args)).unwrap()
    }
    fn payload(&self) -> String {
        let root = self.0.path().join("settings");
        fs::create_dir_all(&root).unwrap();
        let store = TorrentStore::open(&root).unwrap();
        let bytes = b"local-only CLI torrent lifecycle fixture";
        let source = self.0.path().join("opaque.vbsp");
        fs::write(&source, bytes).unwrap();
        let meta = create_single_file_torrent(&source, &[], None).unwrap();
        let hash = meta.info_hash_hex;
        let digest = format!("{:x}", Sha256::digest(bytes));
        store
            .save_verified_payload(&hash, "opaque.vbsp", bytes, &digest)
            .unwrap();
        store.save_metainfo(&hash, &meta.torrent_bytes).unwrap();
        store
            .upsert_entry(TorrentCatalogEntry {
                name: "opaque.vbsp".into(),
                info_hash: hash.clone(),
                repo_name: Some("fixture".into()),
                repo_id: None,
                package_coord: Some("org.test/pkg@1.0.0".into()),
                encrypted: true,
                payload_sha256: digest,
                content_sha256: None,
                total_bytes: bytes.len() as u64,
                trackers: vec![],
                magnet_uri: meta.magnet_uri,
                torrent_file_path: store.metainfo_path(&hash).unwrap(),
                payload_dir: store.payload_dir(&hash).unwrap(),
                payload_filename: "opaque.vbsp".into(),
                paused: false,
                role: TorrentRole::Seed,
                created_at_unix: 1,
            })
            .unwrap();
        hash
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn await_ready(child: &mut Process, path: &Path) -> Value {
    let start = Instant::now();
    loop {
        if let Ok(bytes) = fs::read(path) {
            return serde_json::from_slice(&bytes).unwrap();
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            panic!("seeder exited before readiness: {status}");
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "seeder readiness timed out"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}
fn await_stopped(child: &mut Process) {
    let start = Instant::now();
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "seeder exit: {status}");
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "seeder shutdown timed out"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn torrent_cli_passive_json_human_and_settings() {
    let world = World::new();
    assert_eq!(world.json(&["torrent", "status"])["total"], 0);
    assert_eq!(
        world.json(&["bt", "list"])["entries"],
        serde_json::json!([])
    );
    assert!(
        world
            .ok(&["torrent", "settings"])
            .contains("BitTorrent settings")
    );
    assert!(!world.0.path().join("settings/torrent").exists());
    let changed = world.json(&[
        "torrent",
        "settings",
        "--dht",
        "false",
        "--utp",
        "false",
        "--upnp",
        "false",
        "--port",
        "4321",
        "--add-tracker",
        "http://127.0.0.1:7070/announce",
        "--timeout",
        "12",
    ]);
    assert_eq!(changed["dht_enabled"], false);
    assert_eq!(changed["listen_port"], 4321);
    assert_eq!(changed["download_timeout_secs"], 12);
    world.ok(&["prefs", "set", "vibe.ui.language", "ru"]);
    assert!(
        world
            .ok(&["torrent", "status"])
            .contains("Состояние BitTorrent")
    );
    assert!(
        world
            .ok(&["torrent", "list"])
            .contains("Локальные торренты")
    );
    assert!(
        world
            .ok(&["torrent", "settings"])
            .contains("Настройки BitTorrent")
    );
}

#[test]
fn torrent_cli_catalog_mutations_json_and_human_languages() {
    for language in ["en", "ru"] {
        for json in [true, false] {
            let world = World::new();
            let hash = world.payload();
            world.ok(&["prefs", "set", "vibe.ui.language", language]);
            for verb in ["pause", "resume", "remove"] {
                let mut args = vec!["torrent", verb, &hash];
                if json {
                    args.push("--json");
                }
                world.ok(&args);
            }
            assert_eq!(world.json(&["torrent", "status"])["total"], 0);
        }
    }
}

#[test]
fn torrent_cli_real_seed_ready_status_singleton_stop_file() {
    let world = World::new();
    let hash = world.payload();
    let ready = world.0.path().join("ready.json");
    let stop = world.0.path().join("stop");
    let mut child = Process(
        world
            .command()
            .args([
                "torrent",
                "seed",
                "--loopback-only",
                "--no-dht",
                "--port",
                "0",
                "--ready-file",
                ready.to_str().unwrap(),
                "--stop-file",
                stop.to_str().unwrap(),
                "--json",
            ])
            .spawn()
            .unwrap(),
    );
    let report = await_ready(&mut child, &ready);
    assert_eq!(report["seeded"][0]["info_hash"], hash);
    assert!(
        report["listen_addr"]
            .as_str()
            .unwrap()
            .starts_with("127.0.0.1:")
    );
    assert_eq!(
        world.json(&["torrent", "status"])["seeder"]["running"],
        true
    );
    assert!(
        !world
            .run(&["torrent", "seed", "--loopback-only", "--json"])
            .status
            .success()
    );
    fs::write(stop, b"stop").unwrap();
    await_stopped(&mut child);
    assert!(!world.0.path().join("settings/torrent/seeder.json").exists());
    assert_eq!(
        world.json(&["torrent", "status"])["seeder"]["running"],
        false
    );
}

#[cfg(unix)]
#[test]
fn torrent_cli_sigterm_shutdown_and_stale_pid_detection() {
    let world = World::new();
    world.payload();
    let ready = world.0.path().join("ready.json");
    let mut child = Process(
        world
            .command()
            .args([
                "torrent",
                "seed",
                "--loopback-only",
                "--ready-file",
                ready.to_str().unwrap(),
                "--json",
            ])
            .spawn()
            .unwrap(),
    );
    await_ready(&mut child, &ready);
    let status = Command::new("/bin/kill")
        .args(["-TERM", &child.0.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    await_stopped(&mut child);
    assert!(!world.0.path().join("settings/torrent/seeder.json").exists());
    fs::write(
        world.0.path().join("settings/torrent/seeder.json"),
        br#"{"pid":4294967295,"listen_addr":"127.0.0.1:1","seeded_count":0,"info_hashes":[]}"#,
    )
    .unwrap();
    let status = world.json(&["torrent", "status"]);
    assert_eq!(status["seeder"]["running"], false);
    assert_eq!(status["seeder"]["stale"], true);
}

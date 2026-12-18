//! Telegram catalog plus cached torrent payloads exercise the real install composition offline.
use serde_json::Value;
use std::{fs, path::Path, process::Output};
use tempfile::{TempDir, tempdir};
use vibe_registry::spot::{torrent::config::TorrentStore, transport::FileMockTelegramTransport};
use vibe_test_support::UserScratch;

struct Fixture {
    root: TempDir,
    user: UserScratch,
}
impl Fixture {
    fn new() -> Self {
        let root = tempdir().unwrap();
        FileMockTelegramTransport::new(root.path().join("telegram.json"))
            .with_state(|state| state.add_user("author", "+501", "Author", "111", None))
            .unwrap();
        let fixture = Self {
            root,
            user: UserScratch::new(),
        };
        let out = fixture.run(&["tg", "login", "--no-keyring"], "+501\n111\n");
        assert!(out.status.success(), "{}", diagnostics(&out));
        fixture
    }
    fn run(&self, args: &[&str], input: &str) -> Output {
        self.user
            .vibe()
            .current_dir(self.root.path())
            .env("HOME", &self.user.settings)
            .env(
                "VIBE_SPOT_MOCK_STATE",
                self.root.path().join("telegram.json"),
            )
            .env("NO_COLOR", "1")
            .args(args)
            .write_stdin(input.as_bytes())
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) -> Output {
        let out = self.run(args, "");
        assert!(out.status.success(), "{args:?}: {}", diagnostics(&out));
        out
    }
    fn json(&self, args: &[&str]) -> Value {
        let out = self.ok(args);
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", diagnostics(&out)))
    }
    fn package(&self, version: &str) -> std::path::PathBuf {
        let path = self.root.path().join("package");
        fs::create_dir_all(path.join("vibevm/vibespecs/common")).unwrap();
        fs::write(path.join("vibe.toml"), format!("[package]\ngroup='org.demo'\nname='torrent-flow'\nversion='{version}'\nkind='flow'\nlicense='UPL-1.0'\ndescription='Torrent fixture'\n")).unwrap();
        fs::write(
            path.join("vibevm/vibespecs/common/HELLO.xml"),
            "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Hello torrent</title></spec>\n",
        )
        .unwrap();
        path
    }
}
fn diagnostics(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}
fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}

// Fresh catalog resolution is deliberately forbidden for every Spot carrier in
// offline mode. Held install replay is supported; update cannot open a client.
fn assert_offline_update_rejected_without_io(f: &Fixture) {
    let state_path = f.root.path().join("telegram.json");
    let state_before = fs::read(&state_path).unwrap();
    let lock_before = fs::read(f.root.path().join("vibe.lock")).unwrap();
    let out = f.run(
        &[
            "update",
            "org.demo/torrent-flow",
            "--offline",
            "--assume-yes",
        ],
        "",
    );
    assert!(!out.status.success());
    let text = diagnostics(&out);
    assert!(
        text.contains("Spot package is not in the verified offline store"),
        "{text}"
    );
    assert_eq!(
        fs::read(state_path).unwrap(),
        state_before,
        "offline update contacted Telegram"
    );
    assert_eq!(
        fs::read(f.root.path().join("vibe.lock")).unwrap(),
        lock_before
    );
}

#[test]
fn warmed_telegram_control_also_rejects_offline_update_without_io() {
    let f = Fixture::new();
    f.json(&[
        "registry", "spot", "create", "demo", "--title", "Telegram", "--json",
    ]);
    let package = f.package("1.0.0");
    f.json(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "demo",
        p(&package),
        "--json",
    ]);
    fs::write(f.root.path().join("vibe.toml"), "[project]\nname='reader'\nversion='1.0.0'\n[requires.packages]\n'org.demo/torrent-flow'='=1.0.0'\n").unwrap();
    f.ok(&["install", "--assume-yes"]);
    f.ok(&["update", "org.demo/torrent-flow", "--assume-yes"]);
    f.ok(&["install", "--offline", "--assume-yes"]);
    assert_offline_update_rejected_without_io(&f);
}

#[test]
fn torrent_create_publish_install_update_and_offline_replay_all_protection_modes() {
    for mode in [None, Some("--plain"), Some("--raw")] {
        let f = Fixture::new();
        // --tracker alone selects Torrent; no real tracker or swarm is contacted.
        let mut args = vec![
            "registry",
            "spot",
            "create",
            "demo",
            "--title",
            "Torrent",
            "--tracker",
            "http://127.0.0.1:7070/announce",
            "--json",
        ];
        if let Some(mode) = mode {
            args.push(mode);
        }
        let created = f.json(&args);
        assert_eq!(created["data_transport"], "torrent");
        assert_eq!(created["tracker"], "http://127.0.0.1:7070/announce");
        let config = fs::read_to_string(f.user.settings.join("registry.toml")).unwrap();
        assert!(config.contains("torrent"), "{config}");
        let store = TorrentStore::open(&f.user.settings).unwrap();
        let mut settings = store.load_settings().unwrap();
        settings
            .default_trackers
            .push("udp://127.0.0.1:7071/announce".into());
        store.save_settings(&settings).unwrap();
        let package = f.package("1.0.0");
        let published = f.json(&[
            "registry",
            "spot",
            "pkg",
            "publish",
            "demo",
            p(&package),
            "--tracker",
            "http://127.0.0.1:7072/announce",
            "--json",
        ]);
        let hash = published["info_hash"].as_str().unwrap();
        assert_eq!(hash.len(), 40);
        assert!(published["magnet_uri"].as_str().unwrap().contains(hash));
        let entry = store.get_entry(hash).unwrap().unwrap();
        assert_eq!(entry.encrypted, mode.is_none());
        assert_eq!(entry.trackers.len(), 3);
        // Generic registry publication uses the same result fields, including no-op reuse.
        let generic = f.json(&[
            "registry",
            "publish",
            p(&package),
            "--registry",
            "demo",
            "--json",
        ]);
        assert_eq!(generic["info_hash"], published["info_hash"]);
        assert_eq!(generic["magnet_uri"], published["magnet_uri"]);
        fs::write(f.root.path().join("vibe.toml"), "[project]\nname='reader'\nversion='1.0.0'\n[requires.packages]\n'org.demo/torrent-flow'='=1.0.0'\n").unwrap();
        // Catalog calls use the file mock. Payload resolution must use the authenticated
        // seed cache through LibrqbitTorrentHandler, never a network download.
        f.ok(&["install", "--assume-yes"]);
        f.ok(&["update", "org.demo/torrent-flow", "--assume-yes"]);
        assert!(
            fs::read_to_string(f.root.path().join("vibe.lock"))
                .unwrap()
                .contains("spot://telegram/")
        );
        f.ok(&["install", "--offline", "--assume-yes"]);
        assert_offline_update_rejected_without_io(&f);
        assert!(
            walkdir::WalkDir::new(f.root.path().join("vibevm/vibedeps"))
                .into_iter()
                .flatten()
                .any(|e| e.path().ends_with("vibevm/vibespecs/common/HELLO.xml"))
        );
    }
}

#[test]
fn create_help_and_tracker_validation_are_safe_before_login() {
    let user = UserScratch::new();
    let out = user
        .vibe()
        .args(["registry", "spot", "create", "--help"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("--torrent") && help.contains("--tracker"));
    for tracker in [
        "https://name:secret@tracker.test/announce",
        "https://tracker.test/secret/announce",
        "https://tracker.test/announce?token=secret",
    ] {
        let out = user
            .vibe()
            .args([
                "registry",
                "spot",
                "create",
                "demo",
                "--title",
                "Demo",
                "--tracker",
                tracker,
                "--json",
            ])
            .output()
            .unwrap();
        assert!(!out.status.success());
        let text = diagnostics(&out);
        assert!(!text.contains("secret"), "{text}");
        assert!(text.contains("public"), "{text}");
    }
}

#[test]
fn telegram_publish_json_remains_unchanged() {
    let f = Fixture::new();
    let create = f.json(&[
        "registry", "spot", "create", "demo", "--title", "Telegram", "--json",
    ]);
    assert_eq!(create["data_transport"], "telegram");
    assert!(create.get("tracker").is_none());
    let package = f.package("1.0.0");
    let published = f.json(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "demo",
        p(&package),
        "--json",
    ]);
    let mut keys: Vec<_> = published
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "content_sha256",
            "deleted_old_msg_ids",
            "group",
            "meta_generation",
            "meta_msg_id",
            "meta_reused",
            "name",
            "old_delete_error",
            "parts",
            "pub_id",
            "replaced",
            "repo",
            "version"
        ]
    );
    let generic = f.json(&[
        "registry",
        "publish",
        p(&package),
        "--registry",
        "demo",
        "--json",
    ]);
    let mut keys: Vec<_> = generic
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "content_sha256",
            "deleted_old_msg_ids",
            "dry_run",
            "generation",
            "group",
            "meta_msg_id",
            "meta_reused",
            "name",
            "old_delete_error",
            "registry",
            "replaced",
            "version"
        ]
    );
}

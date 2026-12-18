//! End-to-end caption coordinates and stream separation over an isolated mock service.
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;
use vibe_registry::spot::transport::{FileMockTelegramTransport, PeerId, PeerKind};
struct Fixture {
    root: TempDir,
    mock: FileMockTelegramTransport,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("cwd")).unwrap();
        let mock = FileMockTelegramTransport::new(root.path().join("mock"));
        mock.with_state(|s| {
            s.add_user("a", "+501", "Example User", "111", None);
            s.set_account_username("a", Some("example".into())).unwrap();
            s.configure_qr_login_script("a", 0, false);
        })
        .unwrap();
        Self { root, mock }
    }
    fn setup(&self, c: &mut Command) {
        let r = self.root.path();
        c.current_dir(r.join("cwd"))
            .env("HOME", r)
            .env("VIBE_SETTINGS", r.join("settings"))
            .env("VIBE_SPOT_MOCK_STATE", r.join("mock"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY");
    }
    fn run(&self, args: &[&str], input: &str) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        self.setup(&mut c);
        let mut child = c
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str], input: &str) -> Output {
        let out = self.run(args, input);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }
}
fn package(path: &Path) {
    fs::create_dir_all(path.join("vibevm/vibespecs/common")).unwrap();
    fs::write(
        path.join("vibevm/vibespecs/common/TEST.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Fixture</title></spec>\n",
    )
    .unwrap();
    fs::write(path.join("vibe.toml"),"[package]\ngroup='org.demo'\nname='fixture'\nkind='flow'\nversion='1.0.0'\nlicense='UPL-1.0'\ndescription='demo'\n").unwrap();
}

fn messages(f: &Fixture) -> Vec<serde_json::Value> {
    let raw: serde_json::Value =
        serde_json::from_slice(&fs::read(f.root.path().join("mock")).unwrap()).unwrap();
    raw["peers"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|p| p["messages"].as_array().unwrap().clone())
        .collect()
}
#[test]
fn captions_and_progress_survive_cli_publication() {
    let f = Fixture::new();
    f.ok(&["tg", "login", "--no-keyring"], "+501\n111\n");
    f.ok(
        &["tg", "spot", "create", "demo", "--title", "Release Library"],
        "",
    );
    f.mock
        .with_state(|s| {
            s.seed_peer(
                PeerId("peer_440".into()),
                PeerKind::PublicChannel,
                "Dest",
                "",
                Some("destination".into()),
                "a",
                true,
            )
        })
        .unwrap();
    let post = [
        "tg",
        "spot",
        "export-access",
        "demo",
        "--post",
        "https://t.me/destination",
        "--json",
    ];
    let mut args = post.to_vec();
    args.extend(["--message", "**Key** for _team_"]);
    f.ok(&args, "");
    let file = f.root.path().join("notes.md");
    fs::write(&file, "🚀 **Мир** __ok__ [go](https://example.org)").unwrap();
    let path = file.to_str().unwrap();
    let mut args = post.to_vec();
    args.extend(["--message-file", path]);
    let out = f.ok(&args, "");
    let link = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["share_url"]
        .as_str()
        .unwrap()
        .to_owned();
    let out = f.ok(
        &[
            "--verbose",
            "tg",
            "spot",
            "import",
            "mirror",
            &link,
            "--yes",
        ],
        "",
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("Verifying access descriptor") && stderr.contains("Downloaded document ("),
        "{stderr}"
    );
    assert!(
        !f.run(
            &[
                "tg",
                "spot",
                "export-access",
                "demo",
                "private.json",
                "--message",
                "secret"
            ],
            ""
        )
        .status
        .success()
    );
    args.extend(["--message", "conflict"]);
    assert!(!f.run(&args, "").status.success());
    let pkg = f.root.path().join("pkg");
    package(&pkg);
    let dir = pkg.to_str().unwrap();
    let normal = f.ok(
        &[
            "--plain",
            "registry",
            "publish",
            dir,
            "--registry",
            "demo",
            "--message-file",
            path,
        ],
        "",
    );
    let summary = String::from_utf8(normal.stdout).unwrap();
    assert!(
        summary
            .lines()
            .any(|l| l.contains("Repository") && l.contains("demo")),
        "{summary}"
    );
    assert!(
        summary
            .lines()
            .any(|l| l.contains("Channel") && l.contains("Release Library")),
        "{summary}"
    );
    let normal = String::from_utf8(normal.stderr).unwrap();
    assert!(
        normal.contains("Telegram channel for \"demo\": Release Library"),
        "{normal}"
    );
    assert!(
        normal.contains("Reading repository index for \"demo\" · Release Library"),
        "{normal}"
    );
    assert!(
        normal
            .lines()
            .any(|l| l.contains("Uploading package") && l.contains("to \"Release Library")),
        "{normal}"
    );
    for text in [&summary, &normal] {
        assert!(!text.contains("t.me/+") && !text.contains("joinchat/"));
    }
    assert!(normal.contains("demo"), "{normal}");
    assert!(
        normal.contains("Packing package org.demo/fixture@1.0.0"),
        "{normal}"
    );
    assert!(normal.contains("Uploading package "), "{normal}");
    assert!(
        normal.contains("vibe-spot-meta.json") || normal.contains("meta-gen-"),
        "{normal}"
    );
    assert!(!normal.contains("Reading Telegram message"), "{normal}");
    assert!(!normal.contains("Чтение сообщения Telegram"), "{normal}");
    assert!(
        !normal.contains("Downloading Telegram document"),
        "{normal}"
    );
    assert!(
        !normal.contains("Загрузка документа из Telegram"),
        "{normal}"
    );
    assert!(!normal.contains(dir) && !normal.contains(path), "{normal}");
    assert!(!normal.contains("Key for team"), "{normal}");
    let man = pkg.join("vibe.toml");
    fs::write(
        &man,
        fs::read_to_string(&man).unwrap().replace("1.0.0", "1.0.1"),
    )
    .unwrap();
    let verbose = f.ok(
        &[
            "--plain",
            "--verbose",
            "tg",
            "spot",
            "pkg",
            "publish",
            "demo",
            dir,
            "--message",
            "**v1.0.1** _release_",
        ],
        "",
    );
    let verbose = String::from_utf8(verbose.stderr).unwrap();
    assert!(
        verbose.contains("Reading Telegram message #")
            || verbose.contains("Downloaded document (")
            || verbose.contains("Chat found in local peer cache"),
        "{verbose}"
    );
    assert!(
        !verbose.contains(dir) && !verbose.contains(path),
        "{verbose}"
    );
    assert!(!verbose.contains("v1.0.1 release"), "{verbose}");
    let all = messages(&f);
    for (text, offset, length, count) in [
        ("Key for team", 0, 3, 1),
        ("🚀 Мир ok go", 3, 3, 2), // the access descriptor and the package both use the original text
        ("v1.0.1 release", 0, 6, 1),
    ] {
        let matches: Vec<_> = all.iter().filter(|m| m["text"] == text).collect();
        assert_eq!(matches.len(), count);
        for m in matches {
            assert_eq!(
                m["entities"][0],
                serde_json::json!({"offset":offset,"length":length,"kind":"bold"})
            );
        }
    }
    let index = || {
        serde_json::from_slice::<serde_json::Value>(
            &f.ok(&["registry", "spot", "info", "demo", "--json"], "")
                .stdout,
        )
        .unwrap()["meta_generation"]
            .clone()
    };
    let generation = index();
    let original = all.iter().find(|m| m["text"] == "v1.0.1 release").unwrap();
    let missing = f.run(
        &[
            "registry",
            "spot",
            "pkg",
            "edit-message",
            "not-enrolled",
            "org.demo/fixture@1.0.1",
            "--message-file",
            "nonexistent-caption-file",
        ],
        "",
    );
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("Message file (--message-file) not found")
    );
    let response = f.ok(
        &[
            "registry",
            "spot",
            "pkg",
            "edit-message",
            "demo",
            "org.demo/fixture@1.0.1",
            "--message",
            "**Updated** release",
            "--json",
        ],
        "",
    );
    let report: serde_json::Value = serde_json::from_slice(&response.stdout).unwrap();
    assert!(report["message_id"].is_u64());
    assert_eq!(generation, index());
    let after = messages(&f);
    assert_eq!(after.len(), all.len());
    let edited = after
        .iter()
        .find(|m| m["text"] == "Updated release")
        .unwrap();
    assert_eq!(edited["seq"], original["seq"]);
    assert_eq!(edited["document"], original["document"]);
    assert_eq!(edited["entities"][0]["length"], 7);
    let listing = f.ok(
        &["--verbose", "tg", "spot", "pkg", "list", "demo", "--json"],
        "",
    );
    assert!(serde_json::from_slice::<serde_json::Value>(&listing.stdout).is_ok());
    let listed = f.ok(&["--verbose", "tg", "spot", "pkg", "list", "demo"], "");
    assert!(
        String::from_utf8(listed.stderr)
            .unwrap()
            .contains("Reading repository index for \"demo\"")
    );
    let link = f.ok(
        &["--verbose", "tg", "social-link", "https://t.me/example/42"],
        "",
    );
    assert_eq!(link.stdout, b"spot-telegram-example-42\n");
}

#[test]
fn searches_spot_and_local_metadata_outside_project() {
    let f = Fixture::new();
    let json = |args: &[&str]| {
        serde_json::from_slice::<serde_json::Value>(&f.ok(args, "").stdout).unwrap()
    };
    let dir = f.root.path().join("pkg");
    package(&dir);
    f.ok(&["tg", "login", "--no-keyring"], "+501\n111\n");
    for (name, mode) in [("one", "--plain"), ("two", "--raw")] {
        f.ok(
            &["registry", "spot", "create", name, mode, "--title", name],
            "",
        );
        f.ok(
            &[
                "registry",
                "spot",
                "pkg",
                "publish",
                name,
                dir.to_str().unwrap(),
                "--description",
                "Needle package",
            ],
            "",
        );
    }
    f.mock.with_state(|s| s.clear_calls()).unwrap();
    let rows = json(&["registry", "spot", "search", "needle", "--json"]);
    assert_eq!(rows["hits"].as_array().unwrap().len(), 2);
    assert_eq!(rows["hits"][0]["repo"], "one");
    assert_eq!(rows["hits"][1]["repo"], "two");
    assert_eq!(rows["errors"], serde_json::json!([]));
    f.mock
        .with_state(|s| {
            assert_eq!(
                s.recorded_calls()
                    .iter()
                    .filter(|c| c.op == "download_document")
                    .count(),
                2,
                "one META per peer, no archives"
            )
        })
        .unwrap();
    assert_eq!(
        json(&["registry", "spot", "search", "--repo", "two", "--json"])["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let human = f.ok(&["registry", "spot", "search", "fixture"], "");
    assert!(String::from_utf8_lossy(&human.stdout).contains("org.demo/fixture"));
    assert!(
        json(&["registry", "spot", "search", "absent", "--json"])["hits"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let row = json(&["search", "needle", "--registry", "one", "--json"]);
    assert_eq!(row["hits"][0]["name"], "fixture");
    assert_eq!(row["hits"][0]["source"], "spot");
    f.mock.with_state(|s| s.clear_calls()).unwrap();
    assert_eq!(
        json(&[
            "search",
            "--offline",
            "fixture",
            "--registry",
            "one",
            "--json"
        ])["hit_count"],
        1
    );
    f.mock
        .with_state(|s| assert!(s.recorded_calls().is_empty()))
        .unwrap();
    f.ok(&["registry", "spot", "local-disable", "two"], "");
    assert_eq!(
        json(&["registry", "spot", "search", "", "--json"])["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        json(&["registry", "spot", "search", "", "--repo", "two", "--json"])["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let local = f.root.path().join("local");
    package(&local.join("org.demo/fixture/v1.0.0"));
    let reg = f.root.path().join("settings/registry.toml");
    std::fs::OpenOptions::new()
        .append(true)
        .open(reg)
        .unwrap()
        .write_all(format!("\n[[registry]]\nname='disk'\nurl='{}'\n", local.display()).as_bytes())
        .unwrap();
    assert_eq!(
        json(&["search", "ORG.DEM", "--registry", "disk", "--json"])["hits"][0]["name"],
        "fixture"
    );
    let broken = f.run(&["search", "fixture", "--path", "missing-project"], "");
    assert!(!broken.status.success());
}

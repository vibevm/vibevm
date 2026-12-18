//! Raw archive lifecycle with separate writer, enrolled reader and direct-link consumer.
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::tempdir;
use vibe_registry::spot::transport::FileMockTelegramTransport;

fn run(settings: &Path, state: &Path, cwd: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(cwd)
        .env("VIBE_SETTINGS", settings)
        .env("HOME", settings)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("VIBE_SPOT_MOCK_STATE", state)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn raw_lifecycle_and_share() {
    use vibe_registry::spot::{
        accounts::AccountManager,
        transport::{PeerId, TelegramTransport},
    };
    let writer = tempdir().unwrap();
    let reader = tempdir().unwrap();
    let project = tempdir().unwrap();
    let separate = tempdir().unwrap();
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("mock");
    let mock = FileMockTelegramTransport::new(&state);
    mock.with_state(|s| {
        s.add_user("author", "+501", "Author", "111", None);
        s.add_user("reader", "+502", "Reader", "222", None)
    })
    .unwrap();
    let ok = |h: &Path, cwd: &Path, args: &[&str], input: &str| {
        let out = run(h, &state, cwd, args, input);
        assert!(out.status.success(), "{:?}: {}", args.first(), text(&out));
        String::from_utf8(out.stdout).unwrap()
    };
    let w = |args: &[&str]| ok(writer.path(), tmp.path(), args, "");
    ok(
        writer.path(),
        tmp.path(),
        &["tg", "login", "--no-keyring"],
        "+501\n111\n",
    );
    ok(
        reader.path(),
        tmp.path(),
        &["tg", "login", "--no-keyring"],
        "+502\n222\n",
    );
    let created = w(&[
        "registry",
        "spot",
        "create",
        "raw-demo",
        "--raw",
        "--handle",
        "raw_demo_chan",
        "--title",
        "Raw Demo",
        "--json",
    ]);
    let created: serde_json::Value = serde_json::from_str(&created).unwrap();
    let peer = PeerId(created["peer_id"].as_str().unwrap().into());
    assert!(w(&["registry", "spot", "list"]).contains("raw archives"));
    let pkg = tmp.path().join("pkg");
    fs::create_dir_all(pkg.join("vibevm/vibespecs")).unwrap();
    fs::write(
        pkg.join("vibevm/vibespecs/DEMO.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Fixture</title></spec>\n",
    )
    .unwrap();
    let manifest = |kind: &str, v: &str| {
        fs::write(pkg.join("vibe.toml"),format!("[package]\ngroup='org.demo'\nname='fixture'\nkind='{kind}'\nversion='{v}'\nlicense='UPL-1.0'\ndescription='demo'\n")).unwrap()
    };
    manifest("flow", "1.0.0");
    let dir = pkg.to_str().unwrap();
    w(&["registry", "spot", "pkg", "publish", "raw-demo", dir]);
    manifest("flow", "1.0.1");
    w(&[
        "registry",
        "publish",
        dir,
        "--registry",
        "raw-demo",
        "--zip",
        "--message",
        "**Raw** _zip_",
    ]);
    let acct = AccountManager::for_transport(writer.path(), &mock)
        .resolve_account_for_op(None)
        .unwrap();
    let history = mock
        .get_history_page(&acct.session, &peer, None, 100)
        .unwrap();
    let mut types = vec![];
    for m in history.messages {
        let doc = m.document.unwrap();
        let b = mock
            .download_document(&acct.session, &peer, &doc.doc_id)
            .unwrap();
        match doc.mime_type.as_str() {
            "application/json" => {
                assert_eq!(m.text, "Vibe repository index");
                assert_eq!(doc.filename, "vibe-spot-meta.json");
                assert!(
                    serde_json::from_slice::<serde_json::Value>(&b).unwrap()["generation"]
                        .is_number()
                );
            }
            "application/gzip" => assert!(b.starts_with(b"\x1f\x8b")),
            "application/zip" => {
                assert!(b.starts_with(b"PK\x03\x04"));
                assert_eq!(m.text, "Raw zip");
                assert_eq!(m.entities.len(), 2)
            }
            _ => panic!("unexpected raw repository document"),
        };
        types.push(doc.mime_type)
    }
    assert_eq!(types.len(), 3); // one editable META and two packages
    // A separately enrolled reader must also accept an index posted by an older writer.
    let about = mock.get_peer_info(&acct.session, &peer).unwrap().about;
    let ptr = vibe_registry::spot::peers::parse_head_pointer(&about, &peer).unwrap();
    let id = ptr.msg_id.unwrap();
    let meta = mock
        .get_message_by_id(&acct.session, &peer, id)
        .unwrap()
        .unwrap()
        .document
        .unwrap();
    let bytes = mock
        .download_document(&acct.session, &peer, &meta.doc_id)
        .unwrap();
    let (snapshot, _) = vibe_registry::spot::wire::decode_raw_meta(&bytes, None).unwrap();
    mock.edit_message_document(
        &acct.session,
        &peer,
        id,
        &meta.filename,
        &meta.mime_type,
        &bytes,
        &format!(
            "spot:meta gen={} repo={} pub={}",
            snapshot.generation, snapshot.repo_id, ptr.pub_id
        ),
    )
    .unwrap();
    let rd = |args: &[&str]| ok(reader.path(), project.path(), args, "");
    rd(&[
        "registry",
        "spot",
        "add",
        "raw-reader",
        "spot-telegram-raw_demo_chan",
    ]);
    assert!(
        fs::read_to_string(reader.path().join("registry.toml"))
            .unwrap()
            .contains("carrier = \"raw\"")
    );
    let list: serde_json::Value = serde_json::from_str(&rd(&[
        "registry",
        "spot",
        "pkg",
        "list",
        "raw-reader",
        "--json",
    ]))
    .unwrap();
    let rows = list["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| r["installable"] == true && r["expected_parts"] == 1)
    );
    fs::write(project.path().join("vibe.toml"),"[project]\nname='test'\nversion='1.0.0'\n[requires.packages]\n'org.demo/fixture'='=1.0.1'\n").unwrap();
    rd(&["install", "--assume-yes"]);
    // Exercise the raw document cache itself, independently of the machine package store.
    let cfg =
        vibe_core::GlobalRegistryConfig::load_from(&reader.path().join("registry.toml")).unwrap();
    let before = fs::read(&state).unwrap();
    let offline = vibe_registry::spot::catalog::SpotCatalogClient::open(
        &cfg.registries[0],
        reader.path(),
        std::sync::Arc::new(mock.clone()),
        true,
        Some(peer.clone()),
    )
    .unwrap();
    let cached = offline
        .fetch_package_default("org.demo", "fixture", "1.0.1", None)
        .unwrap();
    assert!(cached.from_cache);
    rd(&["--offline", "install", "--assume-yes"]);
    assert_eq!(fs::read(&state).unwrap(), before);
    mock.edit_peer_about(&acct.session, &peer, "Recover fixture")
        .unwrap();
    w(&["registry", "spot", "recover", "raw-demo"]);
    assert!(
        mock.get_peer_info(&acct.session, &peer)
            .unwrap()
            .about
            .contains("[vibe-spot:v1")
    );
    let refuse = |args: &[&str]| {
        assert!(
            !run(writer.path(), &state, tmp.path(), args, "")
                .status
                .success()
        )
    };
    refuse(&[
        "registry", "spot", "create", "bad", "--title", "Bad", "--raw", "--plain",
    ]);
    refuse(&[
        "registry",
        "spot",
        "create",
        "bad",
        "--title",
        "Bad",
        "--raw",
        "--export-access",
        "access.json",
    ]);
    refuse(&[
        "registry",
        "publish",
        dir,
        "--registry",
        "raw-demo",
        "--cover",
        "unused.png",
        "--dry-run",
    ]);
    for (alias, plain) in [("encrypted", false), ("png", true)] {
        let mut create = vec!["registry", "spot", "create", alias, "--title", "Fixture"];
        if plain {
            create.push("--plain");
            create.extend(["--handle", "raw_test_plain"]);
        }
        w(&create);
        refuse(&["registry", "spot", "pkg", "publish", alias, dir, "--zip"]);
        refuse(&[
            "registry",
            "publish",
            dir,
            "--registry",
            alias,
            "--zip",
            "--dry-run",
        ]);
    }
    refuse(&[
        "registry",
        "spot",
        "add",
        "strict",
        "https://t.me/raw_test_plain",
        "--raw",
    ]);
    let cmd = |zip: bool| {
        let mut args = vec![
            "registry",
            "spot",
            "share",
            dir,
            "--post",
            "@raw_demo_chan",
            "--message",
            "**One-off** _release_",
            "--json",
        ];
        if zip {
            args.push("--zip")
        }
        let v: serde_json::Value = serde_json::from_str(&w(&args)).unwrap();
        v["install_command"].as_str().unwrap().to_owned()
    };
    let command = cmd(true);
    assert!(command.starts_with("vibe install spot-telegram-"));
    fs::write(
        separate.path().join("vibe.toml"),
        "[project]\nname='share-test'\nversion='1.0.0'\n",
    )
    .unwrap();
    ok(
        reader.path(),
        separate.path(),
        &[
            "install",
            command.split_whitespace().last().unwrap(),
            "--assume-yes",
        ],
        "",
    );
    manifest("app", "1.0.2");
    assert!(cmd(false).starts_with("vibe install -g spot-telegram-"));
    w(&["lang", "ru"]);
    assert!(w(&["registry", "spot", "share", "--help"]).contains("Отправить архив"));
    assert!(w(&["registry", "spot", "create", "--help"]).contains("--raw"));
}

//! Ordinary chat links enroll without a key or access file.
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

fn zipped(b: &[u8]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file("access.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b).unwrap();
    z.finish().unwrap().into_inner()
}
#[test]
fn cli_social_chats_and_private_invite() {
    let author = tempdir().unwrap();
    let reader = tempdir().unwrap();
    let project = tempdir().unwrap();
    let scratch = tempdir().unwrap();
    let state = scratch.path().join("mock.json");
    let mock = FileMockTelegramTransport::new(&state);
    mock.with_state(|s| {
        s.add_user("author", "+501", "Author", "111", None);
        s.add_user("reader", "+502", "Reader", "222", None);
    })
    .unwrap();
    let ok = |home: &Path, args: &[&str], input: &str| {
        let o = run(home, &state, project.path(), args, input);
        assert!(o.status.success(), "{:?}: {}", args.first(), text(&o));
        text(&o)
    };
    ok(author.path(), &["tg", "login"], "+501\n111\n");
    ok(reader.path(), &["tg", "login"], "+502\n222\n");
    let create = |alias: &str, kind: &str| {
        let out = ok(
            author.path(),
            &[
                "tg", "spot", "create", alias, "--title", "Demo", "--kind", kind, "--plain",
                "--json",
            ],
            "",
        );
        let json: serde_json::Value = serde_json::from_str(&out).unwrap();
        json["peer_id"]
            .as_str()
            .unwrap()
            .strip_prefix("peer_")
            .unwrap()
            .to_owned()
    };
    let id = create("pubdemo", "public-channel");
    let private = create("privdemo", "private-channel");
    let pkg = scratch.path().join("package");
    fs::create_dir_all(pkg.join("vibevm/vibespecs/common")).unwrap();
    fs::write(pkg.join("vibevm/vibespecs/common/DEMO.xml"), "<spec/>\n").unwrap();
    for (alias, name) in [("pubdemo", "public-pkg"), ("privdemo", "private-pkg")] {
        fs::write(pkg.join("vibe.toml"),format!("[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='plain fixture'\n")).unwrap();
        ok(
            author.path(),
            &["tg", "spot", "pkg", "publish", alias, pkg.to_str().unwrap()],
            "",
        );
    }
    ok(
        reader.path(),
        &[
            "tg",
            "spot",
            "add",
            "pubdemo",
            &format!("spot-telegram-spot_pub_{id}"),
        ],
        "",
    );
    let url = format!("spot-telegram-c-{private}-17-23");
    let refused = run(
        reader.path(),
        &state,
        project.path(),
        &["tg", "spot", "add", "privdemo", &url],
        "",
    );
    assert!(!refused.status.success());
    mock.with_state(|s| {
        s.add_member_with_rights(
            &vibe_registry::spot::transport::PeerId(format!("peer_{private}")),
            "reader",
            vibe_registry::spot::transport::PeerRights::reader_only(),
        )
    })
    .unwrap();
    ok(reader.path(), &["tg", "spot", "add", "privdemo", &url], "");
    let registry = fs::read_to_string(reader.path().join("registry.toml")).unwrap();
    assert!(registry.contains(&format!("https://t.me/c/{private}")));
    assert!(!registry.contains("key_ref"));
    assert!(!author.path().join("tg/private/keys").exists());
    assert!(!reader.path().join("tg/private/keys").exists());
    let locators = author.path().join("tg/private/locators/privdemo");
    let file = fs::read_dir(locators)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let invite = fs::read_to_string(file).unwrap();
    let hash = invite.strip_prefix("https://t.me/+").unwrap();
    let token = format!("spot-telegram-i-{hash}");
    let out = ok(
        reader.path(),
        &["tg", "spot", "add", "byinvite", &token, "--yes"],
        "",
    );
    assert!(!out.contains(hash));
    let config = fs::read_to_string(reader.path().join("registry.toml")).unwrap();
    assert!(config.contains("spot://telegram/") && !config.contains(hash));
}
#[test]
fn cli_import_json_and_zip_attachment() {
    let scratch = tempdir().unwrap();
    let author = tempdir().unwrap();
    let reader = tempdir().unwrap();
    let project = tempdir().unwrap();
    let state = scratch.path().join("telegram.json");
    FileMockTelegramTransport::new(&state)
        .with_state(|s| {
            s.add_user("author", "+15551110001", "Author", "11111", None);
            s.add_user("reader", "+15551110002", "Reader", "22222", None);
        })
        .unwrap();
    let ok = |home: &Path, args: &[&str], input: &str| {
        let out = run(home, &state, project.path(), args, input);
        assert!(out.status.success(), "{args:?}: {}", text(&out));
        text(&out)
    };
    ok(author.path(), &["tg", "login"], "+15551110001\n11111\n");
    let access = scratch.path().join("transfer.json");
    let transfer = access.to_str().unwrap();
    ok(
        author.path(),
        &[
            "tg",
            "spot",
            "create",
            "demo",
            "--kind",
            "private-channel",
            "--title",
            "Demo",
            "--about",
            "install test",
            "--export-access",
            transfer,
        ],
        "",
    );
    let package = scratch.path().join("pkg");
    fs::create_dir_all(package.join("vibevm/vibespecs/common")).unwrap();
    fs::write(
        package.join("vibevm/vibespecs/common/HELLO.xml"),
        "<spec><p>Hello</p></spec>\n",
    )
    .unwrap();
    for version in ["1.0.0", "1.0.1"] {
        fs::write(package.join("vibe.toml"),format!("[package]\ngroup='org.demo'\nname='demo'\nversion='{version}'\nkind='flow'\nlicense='UPL-1.0'\ndescription='Spot flow'\n")).unwrap();
        ok(
            author.path(),
            &[
                "tg",
                "spot",
                "pkg",
                "publish",
                "demo",
                package.to_str().unwrap(),
            ],
            "",
        );
    }
    ok(reader.path(), &["tg", "login"], "+15551110002\n22222\n");
    use vibe_registry::spot::{
        accounts::AccountManager,
        transport::{PeerId, PeerKind, TelegramTransport},
    };
    let mock = FileMockTelegramTransport::new(&state);
    let peer = PeerId("peer_555".into());
    mock.with_state(|s| {
        s.seed_peer(
            peer.clone(),
            PeerKind::PublicChannel,
            "Feed",
            "",
            Some("feed".into()),
            "author",
            true,
        )
    })
    .unwrap();
    let acct = AccountManager::from_settings_dir(author.path())
        .with_keyring(std::sync::Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&state),
        ))
        .resolve_account_for_op(None)
        .unwrap();
    let json = fs::read(&access).unwrap();
    let archive = zipped(&json);
    for (alias, bytes) in [("plain", json.as_slice()), ("zip", archive.as_slice())] {
        let m = mock
            .send_document(
                &acct.session,
                &peer,
                "doc",
                "application/octet-stream",
                bytes,
                "",
            )
            .unwrap();
        let url = if alias == "zip" {
            format!("spot-telegram-feed-{}", m.local_msg_id)
        } else {
            format!("https://t.me/feed/{}", m.local_msg_id)
        };
        ok(
            reader.path(),
            &["tg", "spot", "import", alias, &url, "--yes"],
            "",
        );
    }
    fs::write(project.path().join("vibe.toml"),"[project]\nname='reader'\nversion='1.0.0'\n[requires.packages]\n'org.demo/demo'='=1.0.0'\n").unwrap();
    ok(reader.path(), &["install", "--assume-yes"], "");
    let config = fs::read_to_string(reader.path().join("registry.toml")).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert!(
        !config.contains(value["key_b64"].as_str().unwrap())
            && !config.contains(value["invite"].as_str().unwrap())
    );
}
#[test]
fn cli_social_package_and_remote_access_for_global_app() {
    use vibe_registry::spot::{
        accounts::AccountManager,
        transport::{PeerId, PeerKind, TelegramTransport},
        wire::{
            CoverSpec, EncodeOptions, SpotDocumentKind, SpotKey, encode_document_parts,
            pack_package_dir,
        },
    };
    let home = tempdir().unwrap();
    let project = tempdir().unwrap();
    let scratch = tempdir().unwrap();
    let package = scratch.path().join("package");
    fs::create_dir_all(package.join("vibevm/vibespecs/common")).unwrap();
    fs::write(
        package.join("vibevm/vibespecs/common/HELLO.xml"),
        "<spec/>\n",
    )
    .unwrap();
    let state = scratch.path().join("mock.json");
    let mock = FileMockTelegramTransport::new(&state);
    let public = PeerId("peer_100".into());
    let private = PeerId("peer_200".into());
    mock.with_state(|s| {
        s.add_user("u", "+501", "User", "111", None);
        s.seed_peer(
            public.clone(),
            PeerKind::PublicChannel,
            "packages",
            "",
            Some("packages".into()),
            "u",
            true,
        );
        s.seed_peer(
            private.clone(),
            PeerKind::PrivateChannel,
            "apps",
            "",
            None,
            "u",
            true,
        );
    })
    .unwrap();
    let ok = |args: &[&str], input: &str| {
        let o = run(home.path(), &state, project.path(), args, input);
        assert!(o.status.success(), "{}", text(&o));
        text(&o)
    };
    ok(&["tg", "login"], "+501\n111\n");
    let account = AccountManager::from_settings_dir(home.path())
        .with_keyring(std::sync::Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&state),
        ))
        .resolve_account_for_op(None)
        .unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        "[project]\nname='test'\nversion='1.0.0'\n",
    )
    .unwrap();
    let post = |id: &PeerId, data: &[u8]| {
        mock.send_document(
            &account.session,
            id,
            "pkg",
            "application/octet-stream",
            data,
            "",
        )
        .unwrap()
        .local_msg_id
    };
    let access = scratch.path().join("transfer.json");
    let secret = "REREREREREREREREREREREREREREREREREREREREREQ=";
    fs::write(&access,serde_json::to_vec(&serde_json::json!({"schema":1,"protocol":"vibe-spot-access/1","repo_id":"demo","registry":{"type":"telegram","url":"https://t.me/packages"},"key_b64":secret})).unwrap()).unwrap();
    let json = fs::read(&access).unwrap();
    let key_mid = post(&public, &zipped(&json));
    let keylink = format!("spot-telegram-packages-{key_mid}");
    fs::write(package.join("vibe.toml"),"[package]\ngroup='org.demo'\nname='linked'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='test'\n").unwrap();
    let (tar, _) = pack_package_dir(&package).unwrap();
    let mid = post(&public, &tar);
    ok(
        &[
            "install",
            &format!("spot-telegram-packages-9-{mid}"),
            "--assume-yes",
        ],
        "",
    );
    let lock = fs::read_to_string(project.path().join("vibe.lock")).unwrap();
    assert!(
        lock.contains(&format!("https://t.me/packages/{mid}")) && !lock.contains("spot-telegram-")
    );
    let app_root = scratch.path().join("app-root");
    fs::create_dir(&app_root).unwrap();
    let app = format!(
        r#"[package]
group='org.demo'
name='spot-app'
version='1.0.0'
kind='app'
license='UPL-1.0'
description='Spot test application'
[application]
id='spot-app'
[[installer_options]]
id='fixture'
name='Fixture'
platform='linux'
platform_name='Linux'
arch='x86_64'
[installer_options.installation]
type='shell'
app_root='{}'
install='true'
force_install='true'
uninstall='true'
force_uninstall='true'
"#,
        app_root.display()
    );
    fs::write(package.join("vibe.toml"), app).unwrap();
    let (tar, _) = pack_package_dir(&package).unwrap();
    let (parts, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "demo".into(),
            pub_id: "app".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 100000,
            cover: CoverSpec::Meta,
        },
        &SpotKey::from_base64(secret).unwrap(),
        &tar,
    )
    .unwrap();
    let mid = post(&public, &parts[0]);
    let out = ok(
        &[
            "install",
            "-g",
            &format!("spot-telegram-packages-{mid}"),
            "--access-file",
            &keylink,
            "--assume-yes",
            "--platform",
            "linux",
            "--arch",
            "x86_64",
            "--installer",
            "fixture",
        ],
        "",
    );
    assert!(!out.contains(secret));
}

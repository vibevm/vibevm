//! Standard install and held-source replay against a cross-process mock Telegram server.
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

#[test]
fn spot_cli_repository_lifecycle_and_publication() {
    use vibe_registry::spot::{
        accounts::AccountManager,
        transport::{PeerId, PeerKind, TelegramTransport},
        wire::render_default_cover,
    };
    let home = tempdir().unwrap();
    let reader = tempdir().unwrap();
    let scratch = tempdir().unwrap();
    let project = tempdir().unwrap();
    let pkg = tempdir().unwrap();
    let state = scratch.path().join("mock.json");
    let mock = FileMockTelegramTransport::new(&state);
    let private = PeerId("peer_440".into());
    let plain = PeerId("peer_441".into());
    let dest = PeerId("peer_442".into());
    let invite = mock
        .with_state(|s| {
            s.add_user("a", "+501", "Author", "111", None);
            s.add_user("b", "+502", "Reader", "222", None);
            s.seed_peer(
                plain.clone(),
                PeerKind::PublicChannel,
                "Public",
                "Public biography",
                Some("plainchannel".into()),
                "a",
                true,
            );
            s.seed_peer(
                dest.clone(),
                PeerKind::PublicChannel,
                "Distribution",
                "",
                Some("distribution".into()),
                "a",
                true,
            );
            s.seed_peer(
                private.clone(),
                PeerKind::PrivateChannel,
                "Test",
                "Preserve me",
                None,
                "a",
                true,
            )
        })
        .unwrap();
    let ok = |home: &Path, args: &[&str], input: &str| {
        let o = run(home, &state, project.path(), args, input);
        assert!(o.status.success(), "{}", text(&o));
        text(&o)
    };
    ok(home.path(), &["tg", "login"], "+501\n111\n");
    ok(reader.path(), &["tg", "login"], "+502\n222\n");
    let account = AccountManager::from_settings_dir(home.path())
        .with_keyring(std::sync::Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&state),
        ))
        .resolve_account_for_op(None)
        .unwrap();
    let invite_link = format!("https://t.me/+{invite}");
    let initial = scratch.path().join("initial.json");
    ok(
        home.path(),
        &[
            "tg",
            "spot",
            "init",
            "demo",
            &invite_link,
            "--yes",
            "--export-access",
            initial.to_str().unwrap(),
        ],
        "",
    );
    ok(
        home.path(),
        &[
            "tg",
            "spot",
            "init",
            "plain",
            "https://t.me/plainchannel",
            "--plain",
        ],
        "",
    );
    let before = mock.get_peer_info(&account.session, &private).unwrap();
    assert!(before.about.contains("Preserve me") && before.about.contains("[vibe-spot:v1"));
    let dup = run(
        home.path(),
        &state,
        project.path(),
        &["tg", "spot", "init", "other", &invite_link],
        "",
    );
    assert!(!dup.status.success());
    assert_eq!(
        before.about,
        mock.get_peer_info(&account.session, &private)
            .unwrap()
            .about
    );
    let cfg = fs::read_to_string(home.path().join("registry.toml")).unwrap();
    assert!(cfg.contains("spot://telegram/") && !cfg.contains(&invite));
    for (filename, zip) in [("copy.json", false), ("copy.zip", true)] {
        let dst = scratch.path().join(filename);
        let mut args = vec!["tg", "spot", "export-access", "demo", dst.to_str().unwrap()];
        if zip {
            args.push("--zip");
        }
        ok(home.path(), &args, "");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&dst).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let decoded = vibe_registry::spot::access_source::extract_access_file_from_bytes(
            &fs::read(dst).unwrap(),
        )
        .unwrap();
        assert!(decoded.invite.is_some());
    }
    let posted = ok(
        home.path(),
        &[
            "tg",
            "spot",
            "export-access",
            "demo",
            "--zip",
            "--post",
            "https://t.me/distribution",
            "--json",
        ],
        "",
    );
    let posted: serde_json::Value = serde_json::from_str(&posted).unwrap();
    let link = posted["social_link"].as_str().unwrap();
    assert!(link.starts_with("spot-telegram-distribution-"));
    ok(
        reader.path(),
        &["tg", "spot", "import", "remote", link, "--yes"],
        "",
    );
    let before = fs::read(&state).unwrap();
    for command in [
        vec!["tg", "spot", "local-disable", "demo"],
        vec!["tg", "spot", "set-account", "demo", "default"],
        vec!["tg", "spot", "enable", "demo"],
    ] {
        ok(home.path(), &command, "");
    }
    assert_eq!(before, fs::read(&state).unwrap());
    fs::write(
        project.path().join("vibe.toml"),
        "[project]\nname='fixture'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::create_dir_all(pkg.path().join("vibevm/vibespecs/common")).unwrap();
    fs::write(
        pkg.path().join("vibevm/vibespecs/common/TEST.xml"),
        "<spec/>\n",
    )
    .unwrap();
    fs::write(pkg.path().join("vibe.toml"),"[package]\ngroup='org.demo'\nname='one'\nkind='flow'\nversion='1.0.0'\nlicense='UPL-1.0'\ndescription='demo'\n").unwrap();
    let cover = scratch.path().join("cover.png");
    fs::write(&cover, render_default_cover(&["TEST"]).unwrap()).unwrap();
    let mut args = vec![
        "registry",
        "publish",
        pkg.path().to_str().unwrap(),
        "--registry",
        "demo",
        "--cover",
        cover.to_str().unwrap(),
        "--description",
        "fixture",
        "--json",
    ];
    let snapshot =
        || serde_json::from_slice::<serde_json::Value>(&fs::read(&state).unwrap()).unwrap();
    let before = snapshot();
    let unchanged = || {
        let mut after = snapshot();
        let calls = after["calls"].as_array_mut().unwrap();
        // Preflight may resolve the invite and read the published index, but never post.
        for call in calls.drain(before["calls"].as_array().unwrap().len()..) {
            assert!(
                matches!(
                    call["op"].as_str(),
                    Some(
                        "check_or_join_invite"
                            | "get_peer_info"
                            | "get_message_by_id"
                            | "download_document"
                    )
                ),
                "{call}"
            );
        }
        assert_eq!(before, after);
    };
    args.push("--dry-run");
    let invalid = run(home.path(), &state, project.path(), &args, "");
    assert!(!invalid.status.success(), "{invalid:?}");
    assert!(text(&invalid).contains("requires xmlns"));
    unchanged();
    fs::write(
        pkg.path().join("vibevm/vibespecs/common/TEST.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Fixture</title></spec>\n",
    )
    .unwrap();
    ok(home.path(), &args, "");
    unchanged();
    args.pop();
    ok(home.path(), &args, "");
    ok(
        home.path(),
        &[
            "tg", "spot", "set-meta", "demo", "--title", "Changed", "--about", "New text",
        ],
        "",
    );
    let changed = mock.get_peer_info(&account.session, &private).unwrap();
    assert_eq!(changed.title, "Changed");
    assert!(changed.about.contains("New text") && changed.about.contains("[vibe-spot:v1"));
    mock.edit_peer_about(&account.session, &private, "New text")
        .unwrap();
    ok(home.path(), &["tg", "spot", "recover", "demo"], "");
    let restored = mock.get_peer_info(&account.session, &private).unwrap();
    assert_eq!(restored.about, changed.about);
    let src = || {
        let cfg =
            vibe_core::GlobalRegistryConfig::load_from(&home.path().join("registry.toml")).unwrap();
        vibe_registry::spot::catalog::SpotCatalogClient::open(
            cfg.registries.iter().find(|r| r.name == "demo").unwrap(),
            home.path(),
            std::sync::Arc::new(FileMockTelegramTransport::new(&state)),
            false,
            None,
        )
        .unwrap()
    };
    let old = src().resolve_head(None).unwrap().snapshot.entries[0].clone();
    ok(
        home.path(),
        &[
            "tg",
            "spot",
            "pkg",
            "update-meta",
            "demo",
            "org.demo",
            "one",
            "1.0.0",
            "--description",
            "updated",
            "--cover",
            cover.to_str().unwrap(),
        ],
        "",
    );
    let e = src().resolve_head(None).unwrap().snapshot.entries[0].clone();
    assert_eq!(e.content_sha256, old.content_sha256);
    assert_eq!(e.description.as_deref(), Some("updated"));
    ok(
        home.path(),
        &[
            "tg",
            "spot",
            "pkg",
            "add-redirect",
            "demo",
            "org.demo",
            "one",
            "1.0.0",
            &format!("pub:{}", e.pub_id),
        ],
        "",
    );
    let fetched = src()
        .fetch_package_default("org.demo", "one", "1.0.0", None)
        .unwrap();
    assert_eq!(fetched.content_sha256, e.content_sha256);
    fs::write(project.path().join("vibe.toml"),"[project]\nname='fixture'\nversion='1.0.0'\n[requires.packages]\n'org.demo/one'='=1.0.0'\n").unwrap();
    ok(reader.path(), &["install", "--assume-yes"], "");
    assert!(
        fs::read_to_string(project.path().join("vibe.lock"))
            .unwrap()
            .contains("spot://telegram/")
    );
    let o = ok(
        home.path(),
        &[
            "tg",
            "spot",
            "pkg",
            "delete-messages",
            "demo",
            "org.demo",
            "one",
            "1.0.0",
            "--yes",
            "--json",
        ],
        "",
    );
    let value: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(value["fully_deleted"], true);
    ok(
        home.path(),
        &[
            "tg",
            "spot",
            "create",
            "named",
            "--kind",
            "public-channel",
            "--title",
            "Named",
            "--username",
            "my_spot_chan",
            "--plain",
        ],
        "",
    );
    assert!(
        mock.resolve_public_peer(&account.session, "my_spot_chan")
            .is_ok()
    );
    for input in [
        " https://t.me/team/42/ ",
        "tg://resolve?post=42&domain=team",
    ] {
        assert_eq!(
            ok(home.path(), &["tg", "social-link", input], "")
                .lines()
                .next(),
            Some("spot-telegram-team-42")
        );
    }
}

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
fn cli_tg_share_project_encrypted_and_global_app() {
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
    for (name, sealed) in [("demo", false), ("sealed", true)] {
        fs::write(package.join("vibe.toml"),format!("[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\ndescription='doc'\nlicense='UPL-1.0'\n")).unwrap();
        let (tar, hash) = pack_package_dir(&package).unwrap();
        let mid = if sealed {
            let (parts, _) = encode_document_parts(
                &EncodeOptions {
                    repo_id: "demo".into(),
                    pub_id: "release".into(),
                    kind: SpotDocumentKind::Package,
                    max_chunk_plaintext: 200,
                    cover: CoverSpec::Meta,
                },
                &SpotKey::from_base64(secret).unwrap(),
                &tar,
            )
            .unwrap();
            let mut last = None;
            for png in parts {
                last = Some(post(&public, &png));
            }
            last.unwrap()
        } else {
            post(&public, &tar)
        };
        let url = format!("https://t.me/packages/{mid}");
        if !sealed {
            let manifest = project.path().join("vibe.toml");
            let before = fs::read(&manifest).unwrap();
            let out = run(home.path(), &state, project.path(), &["install", &url], "");
            assert!(!out.status.success());
            assert_eq!(fs::read(manifest).unwrap(), before);
            assert!(!project.path().join("vibe.lock").exists());
        }
        let mut args = vec!["install", &url, "--assume-yes"];
        if sealed {
            args.extend(["--access-file", access.to_str().unwrap()]);
        }
        let output = ok(&args, "");
        let lock = fs::read_to_string(project.path().join("vibe.lock")).unwrap();
        assert!(
            lock.contains(&url) && lock.contains(&format!("sha256:{hash}")),
            "{lock}"
        );
        assert!(!lock.contains(secret) && !output.contains(secret));
    }
    assert!(
        walkdir::WalkDir::new(project.path().join("vibevm/vibedeps"))
            .into_iter()
            .flatten()
            .any(|e| e.file_name() == "HELLO.xml")
    );
    let before = fs::read(&state).unwrap();
    ok(&["--offline", "install", "--assume-yes"], "");
    assert_eq!(fs::read(&state).unwrap(), before);
    let o = run(home.path(), &state, project.path(), &["update"], "");
    assert!(
        !o.status.success() && text(&o).contains("no update channel"),
        "{}",
        text(&o)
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
    let mid = post(&private, &tar);
    let url = format!("https://t.me/c/200/{mid}");
    ok(
        &[
            "install",
            "-g",
            &url,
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
    let o = run(
        home.path(),
        &state,
        project.path(),
        &["update", "-g", "org.demo/spot-app"],
        "",
    );
    assert!(
        !o.status.success() && text(&o).contains("no update channel") && text(&o).contains(&url),
        "{}",
        text(&o)
    );
}

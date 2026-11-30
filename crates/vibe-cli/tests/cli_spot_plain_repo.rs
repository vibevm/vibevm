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

#[test]
fn cli_spot_plain_chat_links_install_and_replay() {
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
            &format!("https://t.me/spot_pub_{id}"),
        ],
        "",
    );
    let url = format!("https://telegram.me/c/{private}/17/23");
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
    fs::write(project.path().join("vibe.toml"),"[project]\nname='plain'\nversion='1.0.0'\n[requires.packages]\n'org.demo/public-pkg'='=1.0.0'\n'org.demo/private-pkg'='=1.0.0'\n").unwrap();
    ok(reader.path(), &["install", "--assume-yes"], "");
    let lock = fs::read_to_string(project.path().join("vibe.lock")).unwrap();
    assert_eq!(lock.matches("spot-ref://telegram/").count(), 2);
    assert!(lock.contains("sha256:"));
    assert!(!lock.contains("t.me/"));
    assert_eq!(
        walkdir::WalkDir::new(project.path().join("vibevm/vibedeps"))
            .into_iter()
            .flatten()
            .filter(|e| e.file_name() == "DEMO.xml")
            .count(),
        2
    );
    let before = fs::read(&state).unwrap();
    ok(reader.path(), &["--offline", "install", "--assume-yes"], "");
    assert_eq!(before, fs::read(&state).unwrap());
    let out = run(
        author.path(),
        &state,
        project.path(),
        &[
            "tg",
            "spot",
            "create",
            "bad",
            "--plain",
            "--title",
            "bad",
            "--export-access",
            scratch.path().join("access").to_str().unwrap(),
        ],
        "",
    );
    assert!(!out.status.success());
    assert!(!scratch.path().join("access").exists());
}

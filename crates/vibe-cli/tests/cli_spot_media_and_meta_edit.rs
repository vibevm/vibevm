//! Exercise presentation-only filenames, cover aliases and META reporting from the public CLI.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::tempdir;
use vibe_registry::spot::transport::FileMockTelegramTransport;
// A generated 8x4 RGB JPEG, kept inline to avoid a binary fixture or another codec dependency.
const JPEG: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAAEAAgDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAf/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAABAX/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCPgK4b/9k=";
fn json(s: String) -> Value {
    serde_json::from_str(&s).unwrap()
}
#[test]
fn renamed_packages_and_shares_install_from_independent_settings() {
    let tmp = tempdir().unwrap();
    let writer = tempdir().unwrap();
    let reader = tempdir().unwrap();
    let project = tempdir().unwrap();
    let pkg = tempdir().unwrap();
    let state = tmp.path().join("mock");
    let mock = FileMockTelegramTransport::new(&state);
    mock.with_state(|s| {
        s.add_user("writer", "+501", "Writer", "111", None);
        s.add_user("reader", "+502", "Reader", "222", None)
    })
    .unwrap();
    let run = |home: &Path, cwd: &Path, args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(cwd)
            .env("VIBE_SETTINGS", home)
            .env("HOME", home)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("VIBE_SPOT_MOCK_STATE", &state)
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
        let o = child.wait_with_output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    for (home, input) in [
        (writer.path(), "+501\n111\n"),
        (reader.path(), "+502\n222\n"),
    ] {
        run(home, tmp.path(), &["tg", "login", "--no-keyring"], input);
    }
    let w = |args: &[&str]| run(writer.path(), tmp.path(), args, "");
    let r = |args: &[&str]| run(reader.path(), project.path(), args, "");
    let image = tmp.path().join("cover.jpg");
    fs::write(&image, STANDARD.decode(JPEG).unwrap()).unwrap();
    let img = image.to_str().unwrap();
    let src = pkg.path().to_str().unwrap();
    let manifest = |version: &str| {
        fs::write(pkg.path().join("vibe.toml"),format!("[package]\ngroup='org.demo'\nname='fixture'\nversion='{version}'\nkind='flow'\nlicense='UPL-1.0'\ndescription='fixture'\n")).unwrap()
    };
    fs::create_dir_all(pkg.path().join("vibevm/vibespecs")).unwrap();
    fs::write(
        pkg.path().join("vibevm/vibespecs/DEMO.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Fixture</title></spec>\n",
    )
    .unwrap();
    let doc = |peer: &str, name: &str| {
        mock.with_state(|s| {
            let v = serde_json::to_value(s).unwrap();
            v["peers"][peer]["messages"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["document"]["filename"] == name)
                .unwrap()
                .clone()
        })
        .unwrap()
    };
    let create = |name: &str, mode: &str, handle: &str| {
        json(w(&[
            "registry", "spot", "create", name, mode, "--handle", handle, "--title", "Fixture",
            "--json",
        ]))["peer_id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let png = create("png", "--plain", "media_png_demo");
    manifest("1.0.0");
    let a = json(w(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "png",
        src,
        "--filename",
        "Pretty-v1.png",
        "--image",
        img,
        "--json",
    ]));
    assert!(doc(&png, "Pretty-v1.png")["thumbnail_bytes_len"].is_null());
    manifest("1.0.1");
    let b = json(w(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "png",
        src,
        "--filename",
        "Other.png",
        "--cover",
        img,
        "--json",
    ]));
    assert_eq!(b["meta_reused"], true);
    assert!(a["meta_msg_id"].is_u64());
    assert_eq!(a["meta_msg_id"], b["meta_msg_id"]);
    r(&[
        "registry",
        "spot",
        "add",
        "rpng",
        "spot-telegram-media_png_demo",
    ]);
    fs::write(project.path().join("vibe.toml"),"[project]\nname='test'\nversion='1.0.0'\n[requires.packages]\n'org.demo/fixture'='=1.0.0'\n").unwrap();
    r(&["install", "--assume-yes"]);
    let raw = create("raw-media", "--raw", "media_raw_demo");
    for (name, handle, flag) in [
        ("raw-media", "media_raw_demo", " --raw"),
        ("png", "media_png_demo", ""),
    ] {
        let link = json(w(&[
            "registry",
            "spot",
            "link",
            name,
            "--json",
            "--offline",
        ]));
        assert_eq!(link["public_url"], format!("https://t.me/{handle}"));
        assert_eq!(
            link["share_command"],
            format!("vibe registry spot add {name} https://t.me/{handle}{flag}")
        );
        assert!(w(&["registry", "spot", "link", name]).contains(&format!("https://t.me/{handle}")));
    }
    let info = json(w(&["registry", "spot", "info", "png", "--json"]));
    assert_eq!(info["about_pointer"], "verified");
    assert_eq!(info["package_count"], 2);
    assert_eq!(info["meta_msg_id"], b["meta_msg_id"]);
    let cached = json(w(&[
        "registry",
        "spot",
        "info",
        "png",
        "--offline",
        "--json",
    ]));
    assert_eq!(cached["about_pointer"], "cached");
    assert_eq!(cached["meta_generation"], info["meta_generation"]);
    assert!(w(&["registry", "spot", "info", "png"]).contains("media_png_demo"));
    manifest("1.0.0");
    let before = json(w(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "raw-media",
        src,
        "--json",
    ]));
    manifest("1.0.1");
    let after = json(w(&[
        "registry",
        "publish",
        src,
        "--registry",
        "raw-media",
        "--zip",
        "--filename",
        "Release-1.0.1.zip",
        "--image",
        img,
        "--new-meta",
        "--json",
    ]));
    assert_eq!(after["meta_reused"], false);
    assert!(after["meta_msg_id"].is_u64());
    assert_ne!(before["meta_msg_id"], after["meta_msg_id"]);
    assert!(
        doc(&raw, "Release-1.0.1.zip")["thumbnail_bytes_len"]
            .as_u64()
            .unwrap()
            > 0
    );
    let human = w(&[
        "registry",
        "spot",
        "pkg",
        "update-meta",
        "raw-media",
        "org.demo",
        "fixture",
        "1.0.1",
        "--image",
        img,
    ]);
    assert!(human.contains("edited in place"), "{human}");
    fs::write(
        pkg.path().join("vibevm/vibespecs/DEMO.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Changed</title></spec>\n",
    )
    .unwrap();
    let replaced = json(w(&[
        "publish",
        src,
        "--registry",
        "raw-media",
        "--replace",
        "--delete-old",
        "--json",
    ]));
    assert_eq!(replaced["replaced"], true);
    assert_eq!(replaced["deleted_old_msg_ids"].as_array().unwrap().len(), 1);
    assert!(replaced["old_delete_error"].is_null());
    manifest("1.0.2");
    let share = json(w(&[
        "registry",
        "spot",
        "share",
        src,
        "--post",
        "@media_raw_demo",
        "--filename",
        "Gift.tar.gz",
        "--image",
        img,
        "--json",
    ]));
    assert!(
        doc(&raw, "Gift.tar.gz")["thumbnail_bytes_len"]
            .as_u64()
            .unwrap()
            > 0
    );
    let standalone = tempdir().unwrap();
    fs::write(
        standalone.path().join("vibe.toml"),
        "[project]\nname='consumer'\nversion='1.0.0'\n",
    )
    .unwrap();
    let link = share["install_command"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap();
    run(
        reader.path(),
        standalone.path(),
        &["install", link, "--assume-yes"],
        "",
    );
    assert!(
        fs::read_to_string(standalone.path().join("vibe.lock"))
            .unwrap()
            .contains("1.0.2")
    );
    // A verified, previously indexed post can be collected, but unrelated files (even
    // those named like META or archives), standalone package shares and text cannot.
    use vibe_registry::spot::{
        accounts::AccountManager,
        transport::{PeerId, TelegramTransport},
    };
    let mgr = AccountManager::for_transport(writer.path(), &mock);
    let acct = mgr.resolve_account_for_op(None).unwrap();
    let peer = PeerId(raw.clone());
    let mut protected = vec![
        mock.send_text(&acct.session, &peer, "hello")
            .unwrap()
            .local_msg_id,
    ];
    for name in [
        "notes.pdf",
        "vibe-spot-meta.json",
        "not-a-package-part-0.png",
        "notes.zip",
    ] {
        protected.push(
            mock.send_document(
                &acct.session,
                &peer,
                name,
                "application/octet-stream",
                b"ordinary human file",
                "spot:package not proof",
            )
            .unwrap()
            .local_msg_id,
        );
    }
    let original = doc(&raw, "fixture-1.0.0.tar.gz")["shared_msg_id"]
        .as_u64()
        .unwrap();
    let current_index = after["meta_msg_id"].as_u64().unwrap();
    protected.push(current_index);
    protected.push(doc(&raw, "Gift.tar.gz")["shared_msg_id"].as_u64().unwrap());
    w(&[
        "registry",
        "spot",
        "pkg",
        "remove",
        "raw-media",
        "org.demo/fixture@1.0.0",
    ]);
    let preview = json(w(&[
        "registry",
        "spot",
        "gc",
        "raw-media",
        "--all-archives",
        "--dry-run",
        "--json",
    ]));
    let selected = preview["orphans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["msg_id"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert!(preview["deleted_msg_ids"].as_array().unwrap().is_empty());
    assert!(selected.contains(&original));
    assert!(selected.contains(&before["meta_msg_id"].as_u64().unwrap()));
    let exists = |id| {
        mock.get_message_by_id(&acct.session, &peer, id)
            .unwrap()
            .is_some()
    };
    for id in &selected {
        assert!(exists(*id));
    }
    for id in &protected {
        assert!(!selected.contains(id));
    }
    let deleted = json(w(&[
        "registry",
        "spot",
        "prune",
        "raw-media",
        "--all-archives",
        "--yes",
        "--json",
    ]));
    assert_eq!(deleted["deleted_msg_ids"], serde_json::json!(selected));
    for id in protected {
        assert!(exists(id));
    }
    for id in selected {
        assert!(!exists(id));
    }
    let dest = tmp.path().join("post-gc-install");
    w(&[
        "registry",
        "spot",
        "pkg",
        "install",
        "raw-media",
        "org.demo/fixture@1.0.1",
        "--to",
        dest.to_str().unwrap(),
    ]);
    w(&["lang", "ru"]);
    let help = w(&["registry", "spot", "pkg", "publish", "--help"]);
    for word in [
        "--filename",
        "Имя документа",
        "--image",
        "миниатюры",
        "--new-meta",
        "новое сообщение META",
        "--cover",
    ] {
        assert!(help.contains(word), "{word}");
    }
    let missing_img = tmp.path().join("no-such-cover.jpg");
    let bad = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args([
            "registry",
            "spot",
            "pkg",
            "publish",
            "raw-media",
            pkg.path().to_str().unwrap(),
            "--image",
            missing_img.to_str().unwrap(),
        ])
        .current_dir(tmp.path())
        .env("VIBE_SETTINGS", writer.path())
        .env("HOME", writer.path())
        .env("VIBE_SPOT_MOCK_STATE", &state)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(
        err.contains("Не найден файл изображения (--image)")
            && err.contains("no-such-cover.jpg")
            && err.contains("решение")
            && !err.contains("Подключение к демону")
            && !err.contains("Поиск чата"),
        "{err}"
    );
}

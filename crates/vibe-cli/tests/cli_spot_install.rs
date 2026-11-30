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
fn cli_spot_project_install_offline_and_forgotten_update() {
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
    ok(
        reader.path(),
        &["tg", "spot", "import", "demo", transfer, "--yes"],
        "",
    );
    fs::write(project.path().join("vibe.toml"),"[project]\nname='reader'\nversion='1.0.0'\n[requires.packages]\n'org.demo/demo'='=1.0.0'\n").unwrap();
    let mut surface = ok(reader.path(), &["install", "--assume-yes"], "");
    let lock = fs::read_to_string(project.path().join("vibe.lock")).unwrap();
    for command in ["info", "link"] {
        for json in [true, false] {
            let mut args = vec!["registry", "spot", command, "demo"];
            if json {
                args.push("--json");
            }
            let card = ok(author.path(), &args, "");
            if command == "link" {
                assert!(card.contains("export-access demo access.zip --zip"));
            }
            assert!(!card.contains("+15551110001"));
            surface.push_str(&card);
        }
    }
    surface.push_str(&lock);
    assert!(lock.contains("spot://telegram/"));
    assert!(lock.contains("sha256:"));
    assert!(
        walkdir::WalkDir::new(project.path().join("vibevm/vibedeps"))
            .into_iter()
            .flatten()
            .any(|entry| entry.path().ends_with("vibevm/vibespecs/common/HELLO.xml"))
    );
    let old_lock = fs::read(project.path().join("vibe.lock")).unwrap();
    let held_row = || {
        vibe_core::manifest::Lockfile::read(project.path().join("vibe.lock"))
            .unwrap()
            .packages
            .remove(0)
    };
    let old = held_row();
    let slot = walkdir::WalkDir::new(project.path().join("vibevm/vibedeps"))
        .into_iter()
        .flatten()
        .find(|e| e.path().ends_with("vibevm/vibespecs/common/HELLO.xml"))
        .unwrap()
        .into_path();
    ok(
        author.path(),
        &[
            "registry", "spot", "pkg", "remove", "demo", "org.demo", "demo", "1.0.0",
        ],
        "",
    );
    let manifest = package.join("vibe.toml");
    fs::write(
        &manifest,
        fs::read_to_string(&manifest)
            .unwrap()
            .replace("1.0.1", "1.0.0"),
    )
    .unwrap();
    fs::write(
        package.join("vibevm/vibespecs/common/HELLO.xml"),
        "<spec>replacement</spec>\n",
    )
    .unwrap();
    let published = ok(
        author.path(),
        &[
            "registry",
            "spot",
            "pkg",
            "publish",
            "demo",
            package.to_str().unwrap(),
            "--json",
        ],
        "",
    );
    let new_hash = serde_json::from_str::<serde_json::Value>(&published).unwrap()["content_sha256"]
        .as_str()
        .unwrap()
        .to_owned();
    for args in [vec!["install"], vec!["update", "org.demo/demo"]] {
        let note = ok(reader.path(), &args, "");
        assert!(
            note.contains(&old.content_hash.as_str()[..19])
                && note.contains(&new_hash[..12])
                && note.contains("--refresh"),
            "{note}"
        );
        assert_eq!(
            fs::read(project.path().join("vibe.lock")).unwrap(),
            old_lock
        );
        assert!(fs::read_to_string(&slot).unwrap().contains("Hello"));
    }
    ok(
        reader.path(),
        &["install", "org.demo/demo", "--refresh", "--assume-yes"],
        "",
    );
    assert_eq!(
        held_row().content_hash.as_str(),
        format!("sha256:{new_hash}")
    );
    assert_eq!(held_row().source_url, old.source_url);
    assert!(fs::read_to_string(&slot).unwrap().contains("replacement"));
    assert!(!ok(reader.path(), &["install"], "").contains("--refresh"));
    // Install an app from the same Spot repo, with a harmless fixture shell installer.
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
    surface.push_str(&ok(
        reader.path(),
        &[
            "install",
            "-g",
            "--assume-yes",
            "org.demo/spot-app",
            "--platform",
            "linux",
            "--arch",
            "x86_64",
            "--installer",
            "fixture",
        ],
        "",
    ));
    // A publisher may withdraw and republish the same version. The reader must
    // distinguish Spot's canonical package digest from the machine-store digest.
    let hashes = reader.path().join("applications/content-hashes.json");
    let installed = fs::read(&hashes).unwrap();
    ok(
        author.path(),
        &[
            "registry", "spot", "pkg", "remove", "demo", "org.demo", "spot-app", "1.0.0",
        ],
        "",
    );
    fs::write(
        package.join("vibevm/vibespecs/common/HELLO.xml"),
        "<spec>app replacement</spec>\n",
    )
    .unwrap();
    ok(
        author.path(),
        &[
            "registry",
            "spot",
            "pkg",
            "publish",
            "demo",
            package.to_str().unwrap(),
        ],
        "",
    );
    for args in [
        vec!["app", "outdated", "-g"],
        vec!["install", "-g", "org.demo/spot-app@=1.0.0"],
        vec!["update", "-g", "org.demo/spot-app"],
    ] {
        let warning = ok(reader.path(), &args, "");
        assert!(warning.contains("--refresh"), "{warning}");
        assert_eq!(fs::read(&hashes).unwrap(), installed);
    }
    ok(
        reader.path(),
        &[
            "update",
            "-g",
            "org.demo/spot-app",
            "--refresh",
            "--assume-yes",
        ],
        "",
    );
    assert_ne!(fs::read(&hashes).unwrap(), installed);
    assert!(!ok(reader.path(), &["app", "outdated", "-g"], "").contains("--refresh"));
    ok(reader.path(), &["tg", "spot", "forget", "demo"], "");
    let before = fs::read(&state).unwrap();
    surface.push_str(&ok(
        reader.path(),
        &["--offline", "install", "--assume-yes"],
        "",
    ));
    assert_eq!(fs::read(&state).unwrap(), before);
    let update = run(reader.path(), &state, project.path(), &["update"], "");
    assert!(!update.status.success());
    let error = text(&update);
    assert!(error.contains("not configured or is disabled"), "{error}");
    surface.push_str(&error);
    let update = run(
        reader.path(),
        &state,
        project.path(),
        &["update", "-g", "org.demo/spot-app"],
        "",
    );
    let error = text(&update);
    assert!(!update.status.success());
    assert!(
        error.contains("not configured or is disabled") && error.contains("spot://telegram/"),
        "{error}"
    );
    surface.push_str(&error);
    let access: serde_json::Value = serde_json::from_slice(&fs::read(access).unwrap()).unwrap();
    for field in ["key_b64", "invite"] {
        let secret = access[field].as_str().unwrap();
        assert!(
            !surface.contains(secret),
            "private {field} appeared in output"
        );
    }
    assert!(!surface.contains("msg:"));
}

//! Portable repo package install, ownership, and teardown through the CLI.
use std::{io::Write, path::Path, process::Stdio};

#[test]
fn spot_exports_enroll_without_promoting_credentials() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let state = root.join("mock.json");
    let server = serde_json::json!({"next_seq":1,"clock_unix":1795900000,"users":{"u":{"user_id":"u","phone":"+501","display_name":"Demo","expected_code":"111","password_2fa":null,"next_local_msg_id":1}},"challenges":{},"sessions":{},"peers":{},"invites":{},"documents_b64":{},"faults":[],"calls":[]});
    fs::write(&state, serde_json::to_vec(&server).unwrap()).unwrap();
    let call = |home: &str, args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(args)
            .current_dir(root)
            .env("VIBE_SETTINGS", root.join(home))
            .env("VIBE_SPOT_MOCK_STATE", &state)
            .env("HOME", root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if args.contains(&"login") {
            c.stdin.take().unwrap().write_all(b"+501\n111\n").unwrap();
        }
        let o = c.wait_with_output().unwrap();
        assert!(
            o.status.success(),
            "{args:?} failed: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        [o.stdout, o.stderr].concat()
    };
    for h in ["publisher", "reader"] {
        call(h, &["tg", "login", "--phone"]);
    }
    for (alias, extra) in [
        ("vault", vec!["--export-access", "access.json"]),
        ("plain", vec!["--plain", "--handle", "rpp05_demo"]),
    ] {
        let mut a = vec![
            "registry",
            "spot",
            "create",
            alias,
            "--title",
            "Test repository",
            "--op-id",
            alias,
        ];
        a.extend(extra);
        call("publisher", &a);
        let archive = format!("{alias}.vibepkg");
        call(
            "publisher",
            &[
                "tg",
                "spot",
                "export-package",
                alias,
                "--group",
                "org.test",
                "--name",
                alias,
                "--output",
                &archive,
            ],
        );
        let output = call("reader", &["install", "-g", &archive, "--yes", "--json"]);
        let reg = root.join("reader/registry.toml");
        assert!(fs::read_to_string(&reg).unwrap().contains("provided_by"));
        if alias == "vault" {
            let demo=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../campaigns/repo-packages-and-providers-2026-12/demo/mini-steam-pkg/package").canonicalize().unwrap();
            call(
                "publisher",
                &[
                    "registry",
                    "spot",
                    "pkg",
                    "publish",
                    alias,
                    demo.to_str().unwrap(),
                ],
            );
            let invite_checks = || {
                let mock: serde_json::Value =
                    serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
                mock["calls"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|call| call["op"] == "check_or_join_invite")
                    .count()
            };
            let before = invite_checks();
            call(
                "reader",
                &["install", "-g", "org.arcade/mini-steam", "--yes"],
            );
            assert_eq!(
                invite_checks() - before,
                1,
                "one catalog open for global app install"
            );
            assert!(fs::read_to_string(&reg).unwrap().contains("provider_id"));
            let access: serde_json::Value =
                serde_json::from_slice(&fs::read(root.join("access.json")).unwrap()).unwrap();
            let nested = root.join("nested");
            fs::create_dir(&nested).unwrap();
            fs::copy(root.join("access.json"), nested.join("access.json")).unwrap();
            fs::write(
                nested.join("vibe.toml"),
                r#"[package]
group="org.test"
name="nested-repo"
version="1.0.0"
kind="repo"
license="UPL-1.0"
[[repository]]
alias="second-vault"
type="spot"
access_file="access.json"
"#,
            )
            .unwrap();
            call(
                "publisher",
                &[
                    "registry",
                    "spot",
                    "pkg",
                    "publish",
                    alias,
                    nested.to_str().unwrap(),
                ],
            );
            call(
                "reader",
                &["install", "-g", "org.test/nested-repo", "--yes"],
            );
            call("reader", &["uninstall", "-g", "org.test/nested-repo"]);
            let secret = access["key_b64"].as_str().unwrap().as_bytes();
            assert!(!output.windows(secret.len()).any(|s| s == secret));
            assert_no_secret(&reg, secret);
            assert_no_secret(&root.join("reader/cache"), secret);
            assert_no_secret(&root.join("reader/repos"), secret);
        }
        call("reader", &["uninstall", "-g", alias]);
        assert!(!fs::read_to_string(reg).unwrap().contains(alias));
        let keys = root.join("reader/tg/private/keys");
        assert!(!keys.exists() || fs::read_dir(keys).unwrap().next().is_none());
    }
}
fn assert_no_secret(path: &Path, secret: &[u8]) {
    if path.is_file() {
        assert!(
            !fs::read(path)
                .unwrap()
                .windows(secret.len())
                .any(|b| b == secret),
            "secret retained in {}",
            path.display()
        );
    } else if path.is_dir() {
        for f in fs::read_dir(path).unwrap() {
            assert_no_secret(&f.unwrap().path(), secret)
        }
    }
}
use std::{fs, process::Command};
#[test]
fn repo_archive_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = root.join("src");
    fs::create_dir(&p).unwrap();
    fs::write(
        p.join("vibe.toml"),
        r#"[package]
group="org.test"
name="repo-bundle"
version="1.0.0"
kind="repo"
description="Test repository"
license="UPL-1.0"
[[repository]]
alias="example-registry"
type="monorepo"
url="https://example.invalid/packages.git"
"#,
    )
    .unwrap();
    let settings = root.join("settings");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(args)
            .current_dir(root)
            .env("VIBE_SETTINGS", &settings)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .output()
            .unwrap()
    };
    let good = |args: &[&str]| {
        let o = run(args);
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    };
    good(&["pkg", "pack", "src"]);
    let archive = "repo-bundle-1.0.0.vibepkg";
    assert!(
        !run(&["install", "-g", archive, "--plan-only"])
            .status
            .success()
    );
    assert!(!settings.join("registry.toml").exists());
    good(&["install", "-g", archive]);
    let path = settings.join("registry.toml");
    assert!(fs::read_to_string(&path).unwrap().contains("provided_by"));
    assert!(good(&["list", "-g", "--kind", "repo", "--json"]).contains("repo-bundle"));
    good(&["uninstall", "-g", "org.test/repo-bundle"]);
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("example-registry")
    );
}

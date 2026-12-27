#![deny(unsafe_code)]
//! Canonical registry taxonomy, locale aliases, localized clap, and table regressions.
use serde_json::Value;
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;
use vibe_registry::spot::transport::FileMockTelegramTransport;
struct World(TempDir);
impl World {
    fn new() -> Self {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("project")).unwrap();
        Self(d)
    }
    fn run(&self, args: &[&str], input: &str) -> Output {
        let root = self.0.path();
        let mut p = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(args)
            .current_dir(root.join("project"))
            .env("HOME", root)
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("VIBE_SPOT_MOCK_STATE", root.join("mock"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("NO_COLOR", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = p.stdin.take().unwrap().write_all(input.as_bytes());
        p.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args, "");
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        serde_json::from_str(&self.ok(&args)).unwrap()
    }
}

#[test]
fn language_and_secret_safe_help() {
    let f = World::new();
    let has_box = |s: &str| s.contains('┌') || s.contains('+');
    for a in [&["lang"][..], &["lang", "help"]] {
        let s = f.ok(a);
        assert!(s.contains("en_US") && has_box(&s));
    }
    assert_eq!(f.json(&["lang"])["language"], "en");
    let invalid = f.run(&["lang", "xx"], "");
    let err = String::from_utf8_lossy(&invalid.stderr);
    assert!(!invalid.status.success() && err.contains("xx") && has_box(&err));
    let result = f.json(&["lang", "ru_RU.UTF-8"]);
    assert_eq!(result["language"], "ru");
    assert_eq!(f.json(&["prefs", "get", "vibe.ui.language"])["value"], "ru");
    for (a, example) in [
        (&["tg", "default", "--help"][..], "vibe tg default olegchir"),
        (&["registry", "spot", "--help"], "vibe registry spot list"),
        (&["lang", "--help"], "vibe lang ru_RU"),
    ] {
        let text = f.ok(a);
        assert!(
            text.contains("Использование:") && text.contains("Примеры:") && text.contains(example),
            "{text}"
        );
    }
    for args in [&["tg", "default"][..], &["registry", "spot", "set-depth"]] {
        let o = f.run(args, "");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            !o.status.success()
                && err.contains("обязательные аргументы")
                && err.contains("решение"),
            "{err}"
        );
    }
    let o = f.run(
        &["registry", "spot", "set-depth", "repo", "SECRET_FIXTURE"],
        "",
    );
    assert!(!o.status.success() && !String::from_utf8_lossy(&o.stderr).contains("SECRET_FIXTURE"));
    for s in ["en_EN", "en_US"] {
        assert_eq!(f.json(&["lang", s])["language"], "en");
    }
    assert!(f.ok(&["tg", "default", "--help"]).contains("Examples:"));
}
#[test]
fn canonical_spot_and_compatible_alias() {
    let f = World::new();
    FileMockTelegramTransport::new(f.0.path().join("mock"))
        .with_state(|s| s.add_user("u", "+501", "Fixture", "111", None))
        .unwrap();
    assert!(
        f.run(&["tg", "login", "--no-keyring"], "+501\n111\n")
            .status
            .success()
    );
    f.ok(&[
        "registry",
        "spot",
        "--no-daemon",
        "create",
        "demo",
        "--title",
        "Fixture",
    ]);
    let canonical = f.json(&["registry", "spot", "list"]);
    assert_eq!(canonical, f.json(&["tg", "spot", "list"]));
    f.ok(&["registry", "spot", "set-depth", "demo", "40"]);
    f.ok(&["registry", "spot", "export-access", "demo", "access.json"]);
    assert!(f.0.path().join("project/access.json").exists());
    f.ok(&["lang", "ru"]);
    for (args, header) in [
        (&["tg", "list"][..], "Сеанс"),
        (&["registry", "spot", "list"], "Маршрут"),
        (&["registry", "spot", "pkg", "list", "demo"], "Части"),
    ] {
        let s = f.ok(args);
        assert!(
            (s.contains('│') || s.contains('|')) && s.contains(header),
            "{s}"
        );
    }
    assert_eq!(
        f.json(&["registry", "spot", "list"]),
        f.json(&["tg", "spot", "list"])
    );
    let created = f.json(&[
        "registry",
        "spot",
        "create",
        "plain-pub",
        "--plain",
        "--handle",
        "@plain_pub_demo",
        "--title",
        "Plain Public",
    ]);
    assert_eq!(created["peer_kind"], "public_channel");
    let conflict = f.run(
        &[
            "registry",
            "spot",
            "create",
            "bad-priv",
            "--plain",
            "--kind",
            "private-channel",
            "--handle",
            "plain_priv_demo",
            "--title",
            "Bad",
        ],
        "",
    );
    assert!(!conflict.status.success());
    let err = String::from_utf8_lossy(&conflict.stderr);
    assert!(
        err.contains("--handle") && !err.contains("Подключение к демону"),
        "{err}"
    );
    let alias_ok = f.json(&[
        "registry",
        "spot",
        "create",
        "plain-alias",
        "--plain",
        "--username",
        "plain_alias_demo",
        "--title",
        "Plain Alias",
    ]);
    assert_eq!(alias_ok["peer_kind"], "public_channel");
}

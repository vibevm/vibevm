#![deny(unsafe_code)]
//! Verify language persistence, display-only translation and pipeline contracts.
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
fn help_examples_and_language_setting() {
    let f = World::new();
    for (args, example) in [
        (&["tg", "--help"][..], "vibe prefs set vibe.ui.language ru"),
        (&["tg", "default", "--help"], "vibe tg default olegchir"),
        (
            &["tg", "spot", "--help"],
            "vibe registry spot set-depth demo 50",
        ),
        (
            &["tg", "daemon", "--help"],
            "vibe tg daemon stop-all --force",
        ),
    ] {
        assert!(f.ok(args).contains(example))
    }
    let key = "vibe.ui.language";
    assert_eq!(f.json(&["prefs", "get", key])["value"], "system");
    assert!(
        !f.run(&["prefs", "set", key, "invalid"], "")
            .status
            .success()
    );
    f.ok(&["prefs", "set", key, "ru"]);
    assert_eq!(f.json(&["prefs", "get", key])["value"], "ru");
    let path = f.0.path().join("settings/settings.toml");
    let s = fs::read_to_string(&path).unwrap();
    assert!(s.contains("ru"));
    assert!(f.ok(&["tg", "list"]).contains("Нет подключённых"));
    fs::write(path, "bad=[").unwrap();
    assert!(f.ok(&["tg", "list"]).contains("No Telegram accounts"));
}
#[test]
fn package_help_follows_persisted_language() {
    let f = World::new();
    let cases: &[(&[&str], &str, &str)] = &[
        (&["--help"], "Search", "Искать пакеты"),
        (
            &["registry", "spot", "--help"],
            "orphaned",
            "осиротевшие публикации",
        ),
        (
            &["registry", "spot", "pkg", "--help"],
            "caption",
            "Изменить подпись",
        ),
        (
            &["registry", "spot", "pkg", "publish", "--help"],
            "--delete-old",
            "Удалить проверенные прежние сообщения",
        ),
        (
            &["update", "--help"],
            "--refresh",
            "Повторно получить изменённую версию",
        ),
        (
            &["install", "--help"],
            "--refresh",
            "Повторно получить изменённую версию",
        ),
    ];
    for (args, en, _) in cases {
        assert!(f.ok(args).contains(en));
    }
    f.ok(&["prefs", "set", "vibe.ui.language", "ru"]);
    for (args, _, ru) in cases {
        let output = f.ok(args);
        assert!(output.contains(ru), "missing {ru:?}: {output}");
    }
}

#[test]
fn structured_human_reports_do_not_change_wire_output() {
    let f = World::new();
    FileMockTelegramTransport::new(f.0.path().join("mock"))
        .with_state(|s| s.add_user("u", "+501", "Fixture", "111", None))
        .unwrap();
    assert!(
        f.run(&["tg", "login", "--no-keyring"], "+501\n111\n")
            .status
            .success()
    );
    f.ok(&["tg", "spot", "create", "demo", "--title", "Fixture"]);
    let rows = [
        (
            &["tg", "list"][..],
            "Telegram accounts",
            "Учётные записи Telegram",
        ),
        (&["tg", "status"], "Protection", "Защита"),
        (
            &["tg", "spot", "list"],
            "Spot repositories",
            "Репозитории Spot",
        ),
        (
            &["tg", "spot", "export-access", "demo", "access.json"],
            "Access",
            "Доступ",
        ),
        (&["tg", "daemon", "status"], "stopped", "остановлен"),
    ];
    let mut snapshots = vec![];
    for (a, en, _) in rows {
        let text = f.ok(a);
        assert!(
            text.to_lowercase().contains(&en.to_lowercase()) && !text.trim_start().starts_with('{'),
            "{text}"
        );
        snapshots.push(f.json(a));
    }
    let link = ["tg", "social-link", "https://t.me/example/42"];
    let en = f.run(&link, "");
    assert!(en.status.success());
    f.ok(&["prefs", "set", "vibe.ui.language", "ru"]);
    for ((a, _, ru), expected) in rows.into_iter().zip(snapshots) {
        let text = f.ok(a);
        assert!(
            text.contains(ru) && !text.trim_start().starts_with('{'),
            "{text}"
        );
        assert_eq!(f.json(a), expected)
    }
    let ru = f.run(&link, "");
    assert!(ru.status.success());
    assert_eq!(en.stdout, ru.stdout);
    assert_eq!(
        String::from_utf8(ru.stdout).unwrap(),
        "spot-telegram-example-42\n"
    );
    assert!(String::from_utf8(ru.stderr).unwrap().contains("Пример:"));
    assert!(!f.0.path().join("settings/tg/private/daemon.json").exists());
}

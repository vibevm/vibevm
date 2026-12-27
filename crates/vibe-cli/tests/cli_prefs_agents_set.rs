#![deny(unsafe_code)]

use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

const MARKERS: [&str; 3] = ["VIBE_AGENT_SESSION", "VIBE_AGENT_TOKEN", "VIBE_BOT_ID"];
struct World(tempfile::TempDir);
impl World {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("project")).unwrap();
        Self(root)
    }
    fn l1(&self) -> PathBuf {
        self.0.path().join("settings/settings.toml")
    }
    fn l3(&self) -> PathBuf {
        self.0.path().join("project/.vibe/settings.local.toml")
    }
    fn prefs(&self, args: &[&str]) -> Command {
        let root = self.0.path();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.arg("prefs")
            .args(args)
            .current_dir(root.join("project"))
            .env("HOME", root)
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("NO_COLOR", "1")
            .env("VIBE_NO_DEFAULT_REGISTRY", "1");
        for name in MARKERS {
            cmd.env_remove(name);
        }
        cmd
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.prefs(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        serde_json::from_str(&self.ok(&args)).unwrap()
    }
    fn round_trip(&self, key: &str, input: &str, expected: Value, layer: &str) {
        let report = self.json(&["set", key, input]);
        assert_eq!(report["key"], key);
        assert_eq!(report["value"], expected);
        assert_eq!(report["layer"], layer);
        let path = if layer == "L1" { self.l1() } else { self.l3() };
        assert_eq!(
            fs::canonicalize(report["path"].as_str().unwrap()).unwrap(),
            fs::canonicalize(path).unwrap()
        );
        assert_eq!(self.json(&["get", key])["value"], expected, "{key}");
    }
}

#[test]
fn repository_personal_edits_are_local_not_shared() {
    let w = World::new();
    let key = "agents.repo.hook_setup_run_policy";
    w.ok(&["set", key, "ask", "--layer", "L3"]);
    let local: toml::Table = toml::from_str(&fs::read_to_string(w.l3()).unwrap()).unwrap();
    assert_eq!(
        local["agents"]["repo"]["hook_setup_run_policy"].as_str(),
        Some("ask")
    );
    assert!(!w.l1().exists());
    let out = w
        .prefs(&["set", key, "ask", "--layer", "L2"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!w.0.path().join("project/.vibe/settings.toml").exists());
}

#[test]
fn portable_and_nested_keys_resolve_from_fresh_layers() {
    let w = World::new();
    w.round_trip("agents.scrollback", "2718", json!(2718), "L3");
    w.round_trip("agents.bell", "true", json!(true), "L3");
    w.round_trip("agents.keep_awake", "true", json!("auto"), "L1");
    w.round_trip("agents.drafts.prompt", r#""a\/b""#, json!("a/b"), "L1");
    w.round_trip("agents.theme", r#""dark""#, json!("dark"), "L3");
    w.round_trip(
        "agents.browser.default_search_engine",
        "kagi",
        json!("kagi"),
        "L3",
    );
    w.round_trip("agents.osc52_policy", "deny", json!("deny"), "L1");
    w.round_trip(
        "agents.terminal.background_scrollback_limit",
        "800",
        json!(800),
        "L1",
    );
    w.round_trip("agents.cleanup.merged", "true", json!(true), "L1");
    w.round_trip(
        "agents.osc52_allow_providers",
        r#"["local"]"#,
        json!(["local"]),
        "L3",
    );
    w.round_trip(
        "agents.delivery.settle_ms",
        "{ other = 250 }",
        json!({"other":250}),
        "L3",
    );
    w.round_trip(
        "agents.attention.rules",
        r#"[{ priority = "high" }]"#,
        json!([{"priority":"high"}]),
        "L3",
    );
    let raw = LayeredRaw {
        l1: toml::from_str(&fs::read_to_string(w.l1()).unwrap()).unwrap(),
        l3: toml::from_str(&fs::read_to_string(w.l3()).unwrap()).unwrap(),
        ..Default::default()
    };
    let resolved = AgentSettings::resolve(&raw).unwrap();
    assert_eq!(resolved.settle_ms["other"], 250);
    assert_eq!(resolved.values["scrollback"].as_integer(), Some(2718));
    assert_eq!(resolved.values["cleanup"]["merged"].as_bool(), Some(true));
}

#[test]
fn patch_preserves_neighbors_and_reports_normalized_values() {
    let w = World::new();
    w.ok(&["set", "vibe.ui.language", "ru"]);
    let original = fs::read_to_string(w.l1()).unwrap();
    fs::write(w.l1(), format!("{original}\n[vibemux]\nrepeat_time = 100 # keep\n[agents]\nbell = true\ntheme = 'light' # chosen\n")).unwrap();
    w.ok(&["set", "agents.theme", "dark", "--layer", "L1"]);
    let key = "agents.advanced.http_proxy_bypass_rules";
    w.round_trip(key, "foo; bar", json!("foo,bar"), "L1");
    let text = w.ok(&["set", key, "bar; foo"]);
    for part in [key, "bar,foo", "L1", "settings.toml"] {
        assert!(text.contains(part), "{text}");
    }
    let saved = fs::read_to_string(w.l1()).unwrap();
    for part in [
        original.trim(),
        "repeat_time = 100 # keep",
        "bell = true",
        "theme = \"dark\" # chosen",
    ] {
        assert!(saved.contains(part), "{saved}");
    }
    assert_eq!(w.json(&["get", "vibe.ui.language"])["value"], "ru");
}

#[test]
fn notification_flags_round_trip() {
    let w = World::new();
    for name in ["asking", "review", "shell-bell"] {
        let key = format!("agents.attention.notify.{name}");
        for value in [false, true] {
            w.round_trip(&key, &value.to_string(), json!(value), "L3");
        }
    }
}

#[test]
fn invalid_or_forbidden_edits_leave_layers_intact() {
    let w = World::new();
    w.ok(&["set", "agents.bell", "true"]);
    w.ok(&["set", "agents.osc52_policy", "ask"]);
    let before = [w.l1(), w.l3()].map(|p| fs::read(p).unwrap());
    for (key, value, layer, error) in [
        ("agents.theme", "unknown", "L3", "InvalidValue"),
        ("agents.scrollback", "100001", "L3", "InvalidValue"),
        ("agents.does_not_exist", "true", "L1", "unknown"),
        ("agents.repo.project_secrets", "[]", "L3", "external"),
        ("agents.bell", "false", "L2", "ForbiddenLayer"),
        ("agents.osc52_policy", "deny", "L3", "ForbiddenLayer"),
        (
            "agents.orchestration.worker_cap",
            "8",
            "L3",
            "ForbiddenLayer",
        ),
        ("agents.osc52_allow_providers", "[]", "L1", "ForbiddenLayer"),
    ] {
        let out = w
            .prefs(&["set", key, value, "--layer", layer])
            .output()
            .unwrap();
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(error),
            "{key}: {out:?}"
        );
        assert_eq!(before, [w.l1(), w.l3()].map(|p| fs::read(p).unwrap()));
        assert!(!w.l3().with_file_name("settings.toml").exists());
    }
}

#[test]
fn session_markers_restrict_human_only_edits() {
    let w = World::new();
    for name in MARKERS {
        for (key, value) in [("agents.osc52_policy", "deny"), ("agents.presets", "[]")] {
            let out = w
                .prefs(&["set", key, value])
                .env(name, "1")
                .output()
                .unwrap();
            assert!(
                !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("HumanOnly"),
                "{name}: {out:?}"
            );
        }
    }
    assert!(!w.l1().exists() && !w.l3().exists());
    assert!(
        w.prefs(&["set", "agents.bell", "true"])
            .env(MARKERS[0], "1")
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn proxy_and_mirror_validation_is_atomic() {
    let w = World::new();
    let proxy = "agents.advanced.http_proxy_url";
    let mirror = "agents.advanced.node_dist_mirror_url";
    w.round_trip(
        proxy,
        "socks5://host:1080/",
        json!("socks5://host:1080"),
        "L1",
    );
    w.round_trip(
        mirror,
        "https://cdn.test/node///",
        json!("https://cdn.test/node"),
        "L1",
    );
    for (key, url) in [
        (mirror, "http://host"),
        (mirror, "https://host?q"),
        (proxy, "socks://:80"),
        (proxy, &format!("https://{}", "x".repeat(2041))),
    ] {
        // W6-SET-MGT-002 clears invalid URLs without changing the other field.
        w.round_trip(key, "https://valid.test", json!("https://valid.test"), "L1");
        let other = if key == proxy { mirror } else { proxy };
        let before = w.json(&["get", other]);
        w.round_trip(key, url, json!(""), "L1");
        assert_eq!(w.json(&["get", other]), before);
    }
}

#[test]
fn registered_languages_round_trip() {
    let w = World::new();
    for code in [
        "de", "ja", "zh-Hant", "ko", "zh", "es", "fr", "pt", "tr", "en", "ru", "system",
    ] {
        w.round_trip("vibe.ui.language", code, json!(code), "L1");
    }
}

#[test]
fn proxy_credentials_round_trip_only_for_proxy() {
    use vibe_settings::agents::{redact_proxy_url, validate_proxy_url};
    let world = World::new();
    for scheme in ["http", "https", "socks5"] {
        let url = format!("{scheme}://user:pass@host:8080");
        assert_eq!(
            redact_proxy_url(&validate_proxy_url(&url).unwrap()),
            format!("{scheme}://***@host:8080")
        );
        world.round_trip("agents.advanced.http_proxy_url", &url, json!(url), "L1");
        world.round_trip(
            "agents.advanced.node_dist_mirror_url",
            &url,
            json!(""),
            "L1",
        );
    }
}

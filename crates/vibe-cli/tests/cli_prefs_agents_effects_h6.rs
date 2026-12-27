#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    process::{Child, Command},
    time::{Duration, Instant},
};
use vibe_agents::{
    browser::{self, Tabs},
    runtime::local,
};

struct Host(tempfile::TempDir);
impl Host {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn configure(&self, mut cmd: Command) -> Command {
        let root = self.0.path();
        cmd.current_dir(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID");
        cmd
    }
    fn vibe(&self) -> Command {
        self.configure(Command::new(env!("CARGO_BIN_EXE_vibe")))
    }
    fn save(&self, key: &str, value: &str) {
        let out = self
            .vibe()
            .args(["prefs", "set", &format!("agents.{key}"), value])
            .output()
            .unwrap();
        assert!(out.status.success(), "{key}={value}: {out:?}");
    }
    fn chat(&self, args: &[&str]) -> Value {
        let out = self
            .vibe()
            .args(["agents", "chat"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        v["result"].clone()
    }
}

#[test]
fn browser_settings() {
    // Run the same workspace resolver as Preview without mutating the test runner's environment.
    if let Ok(expected) = std::env::var("H6_EXPECTED_HOST") {
        let tree = std::env::current_dir().unwrap();
        let prefs = browser::preferences_for(&tree);
        let mut tabs = Tabs::default();
        let id = tabs.home(&prefs).unwrap().unwrap();
        let tab = tabs.page(id).unwrap();
        let labeled = expected == "kagi.com";
        let port = if labeled { "8080" } else { "8000" };
        assert_eq!(tab.url(), format!("http://localhost:{port}"));
        let label = tab.label("project/Feature A", &prefs);
        assert_eq!(
            label,
            if labeled {
                "http://feature-a.vibe.localhost:8080"
            } else {
                "http://localhost:8000"
            }
        );
        tab.key("Ctrl+L", true, false);
        tab.address.as_mut().unwrap().text = "a b".into();
        tab.submit_address(&prefs).unwrap();
        assert_eq!(tab.url(), format!("https://{expected}/search?q=%61%20%62"));
        return;
    }
    let host = Host::new();
    for (engine, domain, port, flag) in [
        ("bing", "www.bing.com", 8000, "false"),
        ("kagi", "kagi.com", 8080, "true"),
    ] {
        host.save("browser.default_search_engine", engine);
        host.save("browser.home_page", &format!("http://localhost:{port}"));
        host.save("browser.localhost_worktree_labels", flag);
        let out = host
            .configure(Command::new(std::env::current_exe().unwrap()))
            .env("H6_EXPECTED_HOST", domain)
            .args(["--exact", "browser_settings"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
}

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn lifecycle_settings() {
    let host = Host::new();
    host.save("chat.default_surface", "terminal");
    let mut daemon = Daemon(host.vibe().args(["agents", "daemon"]).spawn().unwrap());
    let root = host.0.path().join("state/runtime");
    let start = Instant::now();
    while local::call(&root, None, "service.health", json!({})).is_err() {
        assert!(
            daemon.0.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(15)
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(host.chat(&["create", "claude"])["kind"], "in_terminal");
    host.save("chat.default_surface", "chat");
    let chat = host.chat(&["create", "claude"]);
    assert_eq!(chat["kind"], "in_chat");
    let id = chat["id"].as_str().unwrap();
    let fence = chat["fence"].to_string();
    let journal = || local::call(&root, None, "sessions.journal", json!({"id":id})).unwrap();
    for flag in ["false", "true"] {
        host.save("chat.auto_continue_usage_limit", flag);
        host.save("chat.idle_compaction", flag);
        let compact = host.chat(&[
            "maintenance",
            id,
            "--fence",
            &fence,
            "--op",
            "compact",
            "--timestamp-ms",
            "1000",
            "--tokens",
            "210000",
            "--idle-minutes",
            "1",
            "--summary",
            "shortened",
        ]);
        let reset = host.chat(&[
            "after-reset",
            id,
            "--fence",
            &fence,
            "--op",
            "reset",
            "--timestamp-ms",
            "2000",
        ]);
        let page = journal();
        if flag == "false" {
            assert_eq!(compact["action"], "none");
            assert_eq!(reset["action"], "none");
            assert_eq!(page["boundary"], 0);
        } else {
            assert_eq!(compact["seq"], 1);
            assert_eq!(reset["seq"], 2);
            assert_eq!(page["boundary"], 2);
            assert!(page.to_string().contains("shortened"));
            assert!(page.to_string().contains("Continue"));
        }
    }
}

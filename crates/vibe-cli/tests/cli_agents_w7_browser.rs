#![deny(unsafe_code)]
use serde_json::Value;
use std::{path::Path, process::Command};
fn call(root: &Path, args: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env_remove("VIBE_SESSION_TOOL_TOKEN")
        .env_remove("VIBE_LAUNCH_TOKEN")
        .args(["agents", "browser"])
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.success(),
        ok,
        "{text} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["ok"], ok);
    if ok {
        v["result"].clone()
    } else {
        v["error"].clone()
    }
}
#[test]
fn tabs_do_not_steal_focus() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| call(dir.path(), args, true);
    let first = run(&["open", "localhost:5173"]);
    assert_eq!(first["url"], "http://localhost:5173");
    assert_eq!(first["focused"], false);
    run(&["open", "https://example.com"]);
    let list = run(&["tabs"]);
    assert_eq!(list["current"], first["id"]);
    assert_eq!(list["tabs"].as_array().unwrap().len(), 2);
    run(&["navigate", "--tab", "2", "localhost:8080"]);
    assert_eq!(
        run(&["snapshot", "--tab", "2"])["url"],
        "http://localhost:8080"
    );
    for cmd in ["console", "network"] {
        assert!(run(&[cmd])["entries"].is_array());
    }
    assert_eq!(run(&["devtools"])["devtools"], true);
    run(&["close", "--tab", "2"]);
    assert_eq!(
        call(dir.path(), &["snapshot", "--tab", "2"], false)["code"],
        "browser_tab_not_found"
    );
}
#[test]
fn policy_requires_interactive_consent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let policy = call(root, &["policy", "--check-app", "1Password"], true);
    assert_eq!(policy["computer_enabled"], false);
    assert_eq!(policy["blocked"], true);
    for arg in ["--computer", "--browser"] {
        assert_eq!(
            call(root, &["policy", arg, "true"], false)["code"],
            "forbidden"
        );
    }
    assert_eq!(
        call(root, &["network", "--include-headers"], false)["code"],
        "browser_tab_not_found"
    );
    assert_eq!(
        call(root, &["open", "file:///etc/passwd"], false)["code"],
        "invalid_address"
    );
}
#[test]
fn invalid_session_cannot_claim_viewer() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(dir.path())
        .env("VIBE_AGENTS_STATE_DIR", dir.path())
        .env("VIBE_SESSION_TOOL_TOKEN", "dummy-secret")
        .env("VIBE_SESSION_TOOL_FILE", dir.path().join("missing"))
        .args(["agents", "browser", "tabs", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains("dummy-secret"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("dummy-secret"));
}

#[test]
fn viewer_headers_and_toml_policy() {
    use vibe_agents::browser::session;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let state = root.join("state");
    let opened = call(root, &["open", "my_app.local:3000"], true);
    assert_eq!(opened["url"], "https://my_app.local:3000/");
    let url = "https://me@my_app.local/x?a=1#frag";
    assert_eq!(call(root, &["navigate", url], true)["url"], url);
    let tree = root.canonicalize().unwrap();
    session::transaction(&state,tree.to_str().unwrap(),|settings,s|{
 settings.computer_enabled=true;settings.hidden_apps.insert("1Password".into(),false);
 s.pages.get_mut(&1).unwrap().network.push(serde_json::json!({"headers":{"Cookie":"private","Authorization":"secret","Accept":"text/html"}}));
 }).unwrap();
    let policy = call(root, &["policy", "--check-app", "1Password"], true);
    assert_eq!(policy["blocked"], false);
    assert_eq!(policy["computer_enabled"], true);
    let text = std::fs::read_to_string(state.join("browser.toml")).unwrap();
    assert!(text.contains("[agents.browser]") && text.contains("[agents.computer]"));
    assert!(!state.join("browser.json").exists());
    let logs = call(root, &["network"], true);
    assert_eq!(logs["entries"][0]["headers"]["Accept"], "text/html");
    assert_eq!(logs["entries"][0]["headers"]["Authorization"], "[redacted]");
    let full = call(root, &["network", "--include-headers"], true);
    assert_eq!(full["entries"][0]["headers"]["Cookie"], "private");
    assert_eq!(call(root, &["network"], true), logs);
}

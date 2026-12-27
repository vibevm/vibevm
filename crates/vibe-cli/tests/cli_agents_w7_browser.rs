#![deny(unsafe_code)]
use serde_json::Value;
use std::{path::Path, process::Command};
fn call(root: &Path, args: &[&str], ok: bool) -> Value {
    call_logged(root, args, ok).0
}
fn call_logged(root: &Path, args: &[&str], ok: bool) -> (Value, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env("VIBE_SETTINGS", root)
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
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(!log.contains("RAW_SECRET") && !text.contains("RAW_SECRET"));
    (
        if ok {
            v["result"].clone()
        } else {
            v["error"].clone()
        },
        log,
    )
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
    session::transaction_at(
        &state,
        &root.join("settings.toml"),
        tree.to_str().unwrap(),
        |settings, s| {
            settings.computer_enabled = true;
            settings.hidden_apps.insert("1Password".into(), false);
            let page = s.pages.get_mut(&1).unwrap();
            page.network.push(request());
            page.console.push(request());
            assert!(!page.network[0].to_string().contains("RAW_SECRET"));
            assert!(!page.console[0].to_string().contains("RAW_SECRET"));
        },
    )
    .unwrap();
    assert!(
        !std::fs::read_to_string(state.join("browser.sessions"))
            .unwrap()
            .contains("RAW_SECRET")
    );
    let policy = call(root, &["policy", "--check-app", "1Password"], true);
    assert_eq!(policy["blocked"], false);
    assert_eq!(policy["computer_enabled"], true);
    let text = std::fs::read_to_string(root.join("settings.toml")).unwrap();
    assert!(text.contains("[agents.browser]") && text.contains("computer_use"));
    assert!(!state.join("browser.json").exists());
    assert!(!state.join("browser.toml").exists());
    let logs = call(root, &["network"], true);
    assert!(logs["entries"][0].get("headers").is_none());
    assert!(logs["entries"][0]["response"].get("headers").is_none());
    assert_eq!(
        logs["entries"][0]["url"],
        "https://example.test/?token=[redacted]"
    );
    let full = call(root, &["network", "--include-headers"], true);
    let row = &full["entries"][0];
    assert_eq!(row["url"], logs["entries"][0]["url"]);
    assert_eq!(row["title"], "page?session_token=[redacted]");
    assert_eq!(row["headers"]["Content-Type"], "application/json");
    for key in PROTECTED {
        assert_eq!(row["headers"][key], "[redacted]");
    }
    assert_eq!(row["response"]["headers"][0]["value"], "[redacted]");
    assert_eq!(call(root, &["network"], true), logs);
}
const PROTECTED: [&str; 9] = [
    "Cookie",
    "Set-Cookie",
    "Authorization",
    "Proxy-Authorization",
    "X-Api-Token",
    "X-Client-Secret",
    "X-Api-Key",
    "X-Session-Id",
    "X-Custom-Auth",
];
fn request() -> Value {
    let mut row = serde_json::json!({"url":"https://example.test/?token=RAW_SECRET","title":"page?session_token=RAW_SECRET","headers":{"Content-Type":"application/json"},"response":{"headers":[{"name":"x-ToKeN-id","value":"RAW_SECRET"}]}});
    for key in PROTECTED {
        row["headers"][key] = format!("RAW_SECRET_{key}").into();
    }
    row
}

#[test]
fn first_browser_start_rewrites_old_logs_once() {
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    let path = state.join("browser.sessions");
    let extra = state.join("browser-network.json");
    call(root.path(), &["open", "localhost:8080"], true);
    fs::remove_file(state.join("browser.redacted.v1")).unwrap();
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let tree = root.path().canonicalize().unwrap();
    data[tree.to_str().unwrap()]["pages"]["1"]["network"] = serde_json::json!([request()]);
    fs::write(&path, data.to_string()).unwrap();
    fs::write(&extra, request().to_string()).unwrap();
    let (_, log) = call_logged(root.path(), &["network", "--include-headers"], true);
    assert_eq!(log.trim(), "browser redacted fields: 24");
    for file in [&path, &extra] {
        let text = fs::read_to_string(file).unwrap();
        assert!(!text.contains("RAW_SECRET"));
        assert!(text.contains("application/json") && text.contains("?token=[redacted]"));
    }
    let before = fs::read(&path).unwrap();
    let (_, log) = call_logged(root.path(), &["network"], true);
    assert!(log.trim().is_empty());
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn browser_open_reports_environment_binary() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let exe = std::env::current_exe().unwrap();
    std::fs::write(
        root.join("settings.toml"),
        r#"agents.browser.chromium_binary_path="invalid""#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("VIBE_SETTINGS", root)
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env_remove("VIBE_SESSION_TOOL_TOKEN")
        .env_remove("VIBE_LAUNCH_TOKEN")
        .env("VIBE_BROWSER_CHROMIUM_BINARY_PATH", &exe)
        .args(["agents", "browser", "open", "localhost:8080", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let v: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(v["chromium_binary_path"], exe.to_string_lossy().as_ref());
}

#[test]
fn history_and_load_commands_are_tab_local() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| call(dir.path(), args, true);
    run(&["open", "a.test"]);
    run(&["open", "other.test"]);
    assert_eq!(
        call(dir.path(), &["back"], false)["code"],
        "history_boundary"
    );
    run(&["navigate", "b.test"]);
    run(&["goto", "c.test"]);
    assert_eq!(run(&["back"])["url"], "https://b.test");
    assert_eq!(run(&["forward"])["url"], "https://c.test");
    run(&["back"]);
    run(&["navigate", "d.test"]);
    assert_eq!(run(&["reload"])["load"], "reloading");
    assert_eq!(run(&["stop"])["load"], "stopped");
    let before = run(&["tabs"]);
    assert_eq!(before["tabs"][0]["url"], "https://d.test");
    assert_eq!(before["tabs"][1]["url"], "https://other.test");
    assert_eq!(
        call(dir.path(), &["forward"], false)["code"],
        "history_boundary"
    );
    assert_eq!(
        call(dir.path(), &["back", "--tab", "2"], false)["code"],
        "history_boundary"
    );
    assert_eq!(before, run(&["tabs"]));
}

#[test]
fn files_require_canonical_worktree_descendants() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir(&root).unwrap();
    let url = |p: &Path| {
        format!(
            "file:///{}",
            p.to_str()
                .unwrap()
                .replace(std::path::MAIN_SEPARATOR, "/")
                .trim_start_matches('/')
        )
    };
    let inside = root.join("page");
    let outside = dir.path().join("outside");
    std::fs::write(&inside, "ok").unwrap();
    std::fs::write(&outside, "private").unwrap();
    call(&root, &["open", &url(&inside)], true);
    call(&root, &["goto", &url(&inside)], true);
    for p in [
        &root,
        &outside,
        &root.join("../outside"),
        &root.join("%2e%2e/outside"),
    ] {
        assert_eq!(
            call(&root, &["navigate", &url(p)], false)["code"],
            "invalid_address"
        );
    }
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink(outside, &link).unwrap();
        call(&root, &["open", &url(&link)], false);
    }
    assert_eq!(call(&root, &["snapshot"], true)["url"], url(&inside));
}

#[test]
fn inspector_filters_cannot_recover_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let run = |args: &[&str]| call(root, args, true);
    run(&["open", "example.test"]);
    run(&["devtools"]);
    vibe_agents::browser::session::transaction_at(
        &root.join("state"),
        &root.join("settings.toml"),
        root.canonicalize().unwrap().to_str().unwrap(),
        |_, s| {
            let page = s.pages.get_mut(&1).unwrap();
            for level in ["info", "error", "warn"] {
                page.console
                    .push(serde_json::json!({"level":level,"message":"?access_token=RAW_SECRET"}));
            }
            for (status, method, path) in [
                (200, "GET", "api"),
                (404, "GET", "api"),
                (200, "POST", "api"),
                (200, "GET", "other"),
            ] {
                let mut row = request();
                row["method"] = method.into();
                row["status"] = status.into();
                row["url"] = format!("https://site.test/{path}?access_token=RAW_SECRET").into();
                page.network.push(row);
            }
        },
    )
    .unwrap();
    let console = run(&["console", "--level", "ERROR"]);
    assert_eq!(
        console["entries"],
        serde_json::json!([{"level":"error","message":"?access_token=[redacted]"}])
    );
    let logs = run(&[
        "network",
        "--method",
        "get",
        "--status",
        "200",
        "--url",
        "/api",
        "--include-headers",
    ]);
    assert_eq!(logs["devtools"], true);
    assert_eq!(logs["entries"].as_array().unwrap().len(), 1);
    let row = &logs["entries"][0];
    assert_eq!(row["headers"]["Content-Type"], "application/json");
    for key in PROTECTED {
        assert_eq!(row["headers"][key], "[redacted]");
    }
    assert_eq!(row["url"], "https://site.test/api?access_token=[redacted]");
    assert_eq!(
        run(&["network", "--url", "RAW_SECRET"])["entries"],
        serde_json::json!([])
    );
    assert!(
        !std::fs::read_to_string(root.join("state/browser.sessions"))
            .unwrap()
            .contains("RAW_SECRET")
    );
}

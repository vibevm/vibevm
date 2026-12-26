#![deny(unsafe_code)]
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output, Stdio},
};
struct Rig(tempfile::TempDir);
impl Rig {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        let dir = self.0.path();
        cmd.env_clear()
            .env("HOME", dir)
            .env("USERPROFILE", dir)
            .env("VIBE_SETTINGS", dir.join(".vibe"))
            .env("VIBE_AGENTS_STATE_DIR", dir.join("state"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .current_dir(dir)
            .stdin(Stdio::null())
            .arg("agents");
        cmd
    }
    fn call(&self, args: &[&str]) -> Output {
        self.command().args(args).arg("--json").output().unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let o = self.call(args);
        assert!(o.status.success(), "{args:?} {o:?}");
        serde_json::from_slice(&o.stdout).unwrap()
    }
}
#[test]
fn mailbox_help_and_file_preflight() {
    let r = Rig::new();
    let help = r
        .command()
        .args(["orchestration", "check", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    for kind in [
        "--types",
        "status",
        "dispatch",
        "worker_done",
        "merge_ready",
        "escalation",
        "handoff",
        "decision_gate",
        "question",
        "heartbeat",
    ] {
        assert!(help.contains(kind), "{help}");
    }
    let root = r.0.path();
    fs::write(root.join("bad"), [255]).unwrap();
    fs::write(root.join("big"), vec![0; 65537]).unwrap();
    fs::write(root.join("ok"), "ok").unwrap();
    for flags in [
        "--body-file bad",
        "--body-file .",
        "--body-file big",
        "--attach .",
        "--attach big",
        "--body ok --body-file ok",
        "--attach ok --attach ok --attach ok --attach ok --attach ok --attach ok --attach ok --attach ok --attach ok",
    ] {
        let cmd = format!("orchestration send --type status --subject note {flags}");
        assert!(
            !r.call(&cmd.split_whitespace().collect::<Vec<_>>())
                .status
                .success(),
            "{flags}"
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("ok", root.join("link")).unwrap();
        for flag in ["--body-file", "--attach"] {
            assert!(
                !r.call(&[
                    "orchestration",
                    "send",
                    "--type",
                    "status",
                    "--subject",
                    "note",
                    flag,
                    "link"
                ])
                .status
                .success()
            );
        }
    }
    let bad = r.call(&[
        "orchestration",
        "inbox",
        "--run",
        "a",
        "--terminal",
        "run:b",
    ]);
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("cross-run"),
        "{bad:?}"
    );
    assert!(!root.join("state/runtime").exists());
}
#[test]
fn mail_files_round_trip() {
    let r = Rig::new();
    struct Stop<'a>(&'a Rig);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            let _ = self.0.call(&["daemon", "--stop"]);
        }
    }
    let _stop = Stop(&r);
    let call = |args: &str| r.json(&args.split_whitespace().collect::<Vec<_>>());
    let run = call("orchestration run-create --objective mail");
    let id = run["result"]["id"].as_str().unwrap();
    fs::write(r.0.path().join("text"), "тест\n").unwrap();
    fs::write(r.0.path().join("binary"), [0, 255]).unwrap();
    let sent = call(
        "orchestration send --subject hello --type status --body-file text --attach binary --attach text",
    );
    let msg = &sent["result"];
    assert_eq!(msg["body"], "тест\n");
    let reply = call(&format!(
        "orchestration reply --id {} --body-file text",
        msg["id"].as_str().unwrap()
    ));
    assert_eq!(reply["result"]["body"], msg["body"]);
    let inbox = call(&format!("orchestration inbox --run {id}"));
    let files = &inbox["result"]["items"][0]["attachments"];
    assert_eq!(files[0]["base64"], "AP8=");
    assert_eq!(files[1]["name"], "text");
    let task = call("orchestration task-create --brief example");
    let task_id = task["result"]["id"].as_str().unwrap();
    call(&format!(
        "orchestration task-update {task_id} --note-file text"
    ));
    assert_eq!(
        call("orchestration task-list")["result"][0]["note"],
        "тест\n"
    );
    let output = r.call(&[
        "orchestration",
        "ask",
        "--question",
        "Bearer private ghp_123 sk-123 password=bad secret=hidden",
        "--wait",
        "--timeout-ms",
        "1",
        "--request",
        "recover-1",
    ]);
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        printed.contains("vibe agents orchestration request-show recover-1"),
        "{printed}"
    );
    for secret in ["private", "ghp_123", "sk-123", "bad", "hidden"] {
        assert!(!printed.contains(secret));
    }
    call("orchestration request-show recover-1");
    call("orchestration run-create --objective other");
    let bad = r.call(&["orchestration", "inbox", "--run", id, "--terminal", "owner"]);
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("cross-run"),
        "{bad:?}"
    );
}
#[test]
fn offline_discovery_and_preflight() {
    let r = Rig::new();
    let schema = r.json(&["agent-context"]);
    assert_eq!(schema["task_statuses"].as_object().unwrap().len(), 5);
    assert!(schema["command_count"].as_u64().unwrap() > 60);
    let bad = r.call(&["terminal", "read", "--cursor", "1", "--screen"]);
    let error: Value = serde_json::from_slice(&bad.stderr).unwrap();
    assert_eq!(error["host"], "local");
    for args in [
        "orchestration worker-start --item 0",
        "orchestration worker-start --item 1 --worktree path:relative",
        "orchestration reset --all --yes",
        "orchestration task-update task_1 --status running",
        "agent launch claude --focus",
        "agent hooks on --yes",
        "terminal read --cursor 1 --screen",
        "terminal send --enter --wait-submit 1",
        "terminal close --terminal test",
        "terminal list --host remote --host local",
        "link add --worktree current --host remote ABC-1",
    ] {
        assert!(
            !r.call(&args.split_whitespace().collect::<Vec<_>>())
                .status
                .success(),
            "{args}"
        )
    }
    assert!(!r.0.path().join("state/runtime").exists());
}
#[test]
fn doctor_exact_text_and_private_diagnostics() {
    let r = Rig::new();
    let dir = r.0.path();
    fs::create_dir_all(dir.join(".vibe/agents")).unwrap();
    fs::create_dir_all(dir.join("state")).unwrap();
    fs::write(
        dir.join("state/mcp-listener.json"),
        r#"{"port":1234,"token":"sensitive-token"}"#,
    )
    .unwrap();
    fs::write(dir.join("state/secrets.json"), r#"{"backend":"file"}"#).unwrap();
    let script = dir.join(".vibe/agents/workspace.toml");
    fs::write(&script, "setup='exit 0'").unwrap();
    let value = r.json(&["doctor"]);
    assert_eq!(value["wsl"]["wake"], false);
    #[cfg(unix)]
    assert_eq!(value["wsl"]["status"], "not-wsl");
    assert_eq!(value["health_lines"].as_array().unwrap().len(), 2);
    assert!(!value.to_string().contains("sensitive-token"));
    let out = r.call(&["doctor", "--run-setup"]);
    assert_eq!(out.status.code(), Some(9), "{out:?}");
    let refusal: Value = serde_json::from_slice(&out.stderr).unwrap();
    let hash = refusal["script_hash"].as_str().unwrap();
    let args = ["doctor", "--run-setup", "--approved-hash", hash];
    assert_eq!(r.json(&args)["setup"], "completed");
    fs::write(script, "setup='exit 0 '").unwrap();
    assert_eq!(r.call(&args).status.code(), Some(9));
}
#[test]
fn folder_link_deltas() {
    let r = Rig::new();
    r.json(&["project", "register", "."]);
    for key in ["BUG-1", "BUG-2", "BUG-1"] {
        r.json(&["link", "add", key]);
    }
    assert_eq!(
        r.json(&["link", "list"])["result"]["links"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        r.json(&["link", "remove", "BUG-1"])["result"]["links"][0],
        "BUG-2"
    );
}
#[cfg(unix)]
#[test]
fn live_socket_work() {
    let r = Rig::new();
    struct Shutdown<'a>(&'a Rig);
    impl Drop for Shutdown<'_> {
        fn drop(&mut self) {
            let _ = self.0.call(&["daemon", "--stop"]);
        }
    }
    let _guard = Shutdown(&r);
    let run = r.json(&[
        "orchestration",
        "run-create",
        "--objective",
        "check",
        "--request",
        "once",
    ]);
    assert_eq!(run["result"]["coordinator"], "owner");
    let root = r.0.path().canonicalize().unwrap();
    let child = root.join("child");
    let parent = root.join("parent");
    let workspace = root.join("workspace");
    for path in [&child, &parent, &workspace] {
        fs::create_dir(path).unwrap();
    }
    let ambient = parent.join(".claude.json");
    fs::write(&ambient, "{}").unwrap();
    let trust = |verb: &str, key: &str, apply: Option<&str>| {
        let mut cmd = r.command();
        cmd.env("CLAUDE_CONFIG_DIR", &parent)
            .args(["orchestration", verb, "--workspace"])
            .arg(&workspace)
            .args(["--env", "OTHER=a=b", "--env"])
            .arg(format!("{key}={}", child.display()))
            .arg("--json");
        if let Some(hash) = apply {
            cmd.args(["--apply", hash]);
        }
        let o = cmd.output().unwrap();
        if apply.is_none() {
            assert_eq!(o.status.code(), Some(8), "{o:?}");
            let refusal: Value = serde_json::from_slice(&o.stderr).unwrap();
            assert_eq!(refusal["code"], "foreign_consent_required");
            return refusal;
        }
        assert!(o.status.success(), "{o:?}");
        let response: Value = serde_json::from_slice(&o.stdout).unwrap();
        response["result"].clone()
    };
    let home_plan = trust("trust-plan", "HOME", None);
    let plan = trust("trust-plan", "CLAUDE_CONFIG_DIR", None);
    assert_eq!(home_plan["plan_hash"], plan["plan_hash"]);
    assert!(!child.join(".claude.json").exists());
    let applied = trust(
        "trust-apply",
        "CLAUDE_CONFIG_DIR",
        Some(plan["plan_hash"].as_str().unwrap()),
    );
    assert_eq!(
        applied["file"],
        serde_json::json!(child.join(".claude.json"))
    );
    assert!(child.join(".claude.json").is_file());
    assert_eq!(fs::read_to_string(ambient).unwrap(), "{}");
    let pane = r.json(&["terminal", "create"]);
    let id = pane["result"]["id"].as_str().unwrap();
    let bulk = r.call(&["terminal", "close", "--tab", id]);
    assert!(!bulk.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&bulk.stdout),
            String::from_utf8_lossy(&bulk.stderr)
        )
        .contains("--apply"),
        "{bulk:?}"
    );
    r.json(&["terminal", "close", "--terminal", id]);
    let refusal = r.json(&["terminal-daemon", "restart"]);
    assert_eq!(
        refusal["result"]["pid"],
        r.json(&["terminal-daemon", "status"])["result"]["pid"]
    );
    assert!(refusal["result"]["notice"].is_string());
    let task = r.json(&["orchestration", "task-create", "--brief", "test"]);
    assert_eq!(task["result"]["status_ru"], "запланирована");
    assert_eq!(task["result"]["status"], "planned");
    let id = task["result"]["id"].as_str().unwrap();
    let g = r.json(&[
        "orchestration",
        "gate-create",
        "--task",
        id,
        "--question",
        "ready?",
    ]);
    r.json(&[
        "orchestration",
        "gate-resolve",
        g["result"]["id"].as_str().unwrap(),
        "--resolution",
        "yes",
    ]);
    assert_eq!(
        r.json(&[
            "orchestration",
            "task-update",
            id,
            "--status",
            "in-progress"
        ])["result"]["status"],
        "in_progress"
    );
    let sent = r.json(&[
        "orchestration",
        "send",
        "--payload",
        r#"{"test":42}"#,
        "--type",
        "status",
        "--subject",
        "ready",
    ]);
    assert_eq!(sent["result"]["payload"]["test"], 42);
    assert_eq!(
        r.json(&["orchestration", "check"])["result"]["items"][0]["subject"],
        "ready"
    );
    assert!(
        !r.command()
            .env("VIBE_SESSION_TOOL_TOKEN", "invalid")
            .args(["orchestration", "run-list"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn destructive_commands_reject_blanket_approval_and_invalid_scopes() {
    let r = Rig::new();
    for args in [
        "terminal close --terminal x --yes",
        "terminal-daemon restart --yes",
        "worktree rm current --yes",
        "terminal close --worktree current",
        "terminal close --terminal x --all",
        "terminal close --terminal x --tab y",
        "terminal close --worktree current --all --tab y",
        "orchestration dispatch-show --item 1 --dispatch x",
    ] {
        assert!(
            !r.call(&args.split_whitespace().collect::<Vec<_>>())
                .status
                .success(),
            "{args}"
        );
    }
}
#[test]
fn nested_hook_consent_changes_only_launch_preferences() {
    let r = Rig::new();
    let path = r.0.path().join(".claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{}").unwrap();
    for action in ["on", "off"] {
        let mut args = vec!["agent", "hooks", action, "--agents", "claude"];
        let out = r.call(&args);
        assert_eq!(out.status.code(), Some(8), "{out:?}");
        let plan: Value = serde_json::from_slice(&out.stderr).unwrap();
        args.extend(["--apply", plan["plan_hash"].as_str().unwrap()]);
        r.json(&args);
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        assert_eq!(
            r.json(&["agent", "hooks", "status", "--agents", "claude"])["result"]["future_launch"]
                ["claude"],
            action == "on"
        );
    }
}
#[test]
fn remove_requires_exact_checkout_consent() {
    let r = Rig::new();
    for args in [
        "init",
        "-c user.name=test -c user.email=test@example.invalid commit --allow-empty -m base",
        "worktree add -b topic topic",
    ] {
        assert!(
            Command::new("git")
                .current_dir(r.0.path())
                .args(args.split_whitespace())
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let out = r.call(&["worktree", "rm", "topic"]);
    assert_eq!(out.status.code(), Some(8), "{out:?}");
    let plan: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(
        r.call(&["worktree", "rm", "topic", "--apply", "wrong"])
            .status
            .code(),
        Some(8)
    );
    r.json(&[
        "worktree",
        "rm",
        "topic",
        "--apply",
        plan["plan_hash"].as_str().unwrap(),
    ]);
    assert!(!r.0.path().join("topic").exists());
}

#[test]
fn preflight_precedes_session_identity() {
    let rig = Rig::new();
    for (args, expected) in [
        ("ask --resume q --options a,b", "only to new questions"),
        (
            "task-update task_1 --status done --note hi",
            "--status or --note",
        ),
        (
            "send --type worker_done --subject done --body ok --to @all",
            "single dispatch",
        ),
    ] {
        let result = rig
            .command()
            .env("VIBE_SESSION_TOOL_TOKEN", "invalid")
            .arg("orchestration")
            .args(args.split_whitespace())
            .arg("--json")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(expected),
            "{result:?}"
        );
    }
}
#[cfg(unix)]
#[test]
fn native_teams_cli_roundtrip() {
    let rig = Rig::new();
    let dir = rig.0.path();
    fs::create_dir(dir.join(".vibe")).unwrap();
    fs::write(
        dir.join(".vibe/settings.toml"),
        "agents.agent_teams_mode=\"native-panes\"",
    )
    .unwrap();
    let output = rig
        .command()
        .env("SHELL", "/bin/custom")
        .args(["teams", "provision", "--shim-dir", ".", "--json"])
        .output()
        .unwrap();
    let result: Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"));
    let team = &result["result"];
    use std::os::unix::fs::PermissionsExt;
    let shim = dir.join("tmux");
    assert_eq!(
        fs::metadata(&shim).unwrap().permissions().mode() & 0o777,
        0o755
    );
    let mut cmd = Command::new(shim);
    cmd.env_clear()
        .current_dir(dir)
        .env("VIBE_SETTINGS", dir.join(".vibe"))
        .env("VIBE_AGENTS_STATE_DIR", dir.join("state"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1");
    for (key, value) in team["env"].as_object().unwrap() {
        cmd.env(key, value.as_str().unwrap());
    }
    let shown = cmd
        .args(["show-options", "-v", "default-shell"])
        .output()
        .unwrap();
    let closed = rig.call(&["teams", "close", "--team", team["team"].as_str().unwrap()]);
    let _ = rig.call(&["daemon", "--stop"]);
    assert!(closed.status.success(), "{closed:?}");
    assert_eq!(shown.stdout, b"/bin/custom\n", "{shown:?}");
}

#[test]
fn note_file_preflight() {
    let r = Rig::new();
    fs::write(r.0.path().join("large"), vec![0; 65537]).unwrap();
    fs::write(r.0.path().join("binary"), [255]).unwrap();
    for (args, expected) in [
        ("missing --status done", "--status"),
        ("missing --note hello", "--note and --note-file"),
        ("missing", "invalid --note-file"),
        ("large", "invalid --note-file"),
        ("binary", "UTF-8"),
    ] {
        let cmd = format!("orchestration task-update task_1 --note-file {args}");
        let out = r.call(&cmd.split_whitespace().collect::<Vec<_>>());
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(expected),
            "{out:?}"
        );
    }
}

#[path = "../src/commands/agents/worktree_cmd/cli_tests.rs"]
mod workspace_cli_tests;

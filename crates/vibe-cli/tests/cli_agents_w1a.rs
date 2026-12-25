#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use Tier1Agent::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Output, Stdio},
};
use vibe_agents::{
    hooks::installer::launch_hook_overlay,
    osc7501::{Records, Scanner},
    *,
};

struct Rig(tempfile::TempDir);
impl Rig {
    fn new() -> Self {
        let t = tempfile::tempdir().unwrap();
        for name in ["home", "work", "state"] {
            fs::create_dir(t.path().join(name)).unwrap()
        }
        fs::write(
            t.path().join("work/vibe.toml"),
            "[project]\nname='fixture'\nversion='1.0.0'\n",
        )
        .unwrap();
        Self(t)
    }
    fn root(&self) -> &Path {
        self.0.path()
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        let home = self.root().join("home");
        cmd.env_clear()
            .env("HERMES_HOME", home.join("hermes"))
            .env(
                "PATH",
                if self.root().join("bin").is_dir() {
                    self.root().join("bin").into_os_string()
                } else {
                    std::env::var_os("PATH").unwrap_or_default()
                },
            )
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("VIBE_SETTINGS", home.join(".vibe"))
            .env("VIBE_AGENTS_STATE_DIR", self.root().join("state"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .current_dir(self.root().join("work"));
        cmd
    }
    fn json(&self, args: &[&str]) -> Value {
        let o = self
            .cmd()
            .arg("agents")
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        decode(o)
    }
    fn apply_hooks(&self, action: &str, agents: &str) -> Value {
        let plan = self.json(&["hooks", action, "--agents", agents, "--dry-run"]);
        self.json(&[
            "hooks",
            action,
            "--agents",
            agents,
            "--apply",
            plan["plan_hash"].as_str().unwrap(),
        ])
    }
    fn mcp(&self, name: &str, args: Value) -> Value {
        let mut c = self
            .cmd()
            .args(["mcp", "serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(c.stdin.take().unwrap(),"{}",json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap();
        let v = decode(c.wait_with_output().unwrap());
        assert_eq!(v["id"], 1, "{v}");
        assert!(v["result"]["structuredContent"].is_object(), "{v}");
        v["result"]["structuredContent"].clone()
    }
    fn emit(&self, s: &AgentsService, p: Tier1Agent, payload: Value) {
        let mut cmd = self.cmd();
        cmd.args(["agents", "hook-emit", p.slug()])
            .envs(launch_hook_overlay(p, s.endpoint().unwrap(), "private-launch").env)
            .env("VIBE_PANE_KEY", format!("tab:{}", p.slug()))
            .env("VIBE_TAB_ID", "tab");
        let notify = payload["type"] == "agent-turn-complete";
        if notify {
            cmd.arg(payload.to_string());
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ack = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ack)
            .unwrap();
        assert_eq!(ack.trim(), "{}");
        if !notify {
            serde_json::to_writer(child.stdin.take().unwrap(), &payload).unwrap()
        }
        assert!(child.wait().unwrap().success());
    }
}
fn decode(o: Output) -> Value {
    assert!(o.status.success(), "{o:?}");
    let raw = String::from_utf8(o.stdout).unwrap();
    for key in [
        "private-launch",
        "launch_token",
        "VIBE_AGENT_HOOK_TOKEN",
        "secret-prompt",
    ] {
        assert!(!raw.contains(key))
    }
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{e}: {raw}"))
}
fn owner(p: Tier1Agent) -> PaneOwner {
    PaneOwner {
        id: format!("tab:{}", p.slug()).into(),
        workspace: WorkspaceRef {
            host: "local".into(),
            worktree_id: "work".into(),
        },
        pid: None,
        provider: Some(p),
        session_id: Some("root".into()),
        launch_token: "private-launch".into(),
        local: true,
        structured: true,
    }
}
#[test]
fn live_hooks_agree_with_cli_and_mcp() {
    let r = Rig::new();
    let mut s =
        AgentsService::held(r.root().join("state"), [Claude, Codex, Qwen].map(owner)).unwrap();
    s.open().unwrap();
    for p in [Claude, Qwen] {
        r.emit(&s,p,json!({"hook_event_name":"UserPromptSubmit","session_id":"root","prompt":"secret-prompt"}))
    }
    r.emit(
        &s,
        Claude,
        json!({"hook_event_name":"Interrupt","session_id":"root"}),
    );
    r.emit(
        &s,
        Qwen,
        json!({"hook_event_name":"PermissionRequest","session_id":"root"}),
    );
    r.emit(
        &s,
        Codex,
        json!({"type":"agent-turn-complete","thread-id":"aux"}),
    );
    let initial = r.json(&["status"]);
    assert_eq!(
        initial["rows"][1]["attention_state"], "unknown",
        "{initial}"
    );
    r.emit(
        &s,
        Codex,
        json!({"type":"agent-turn-complete","thread-id":"root"}),
    );
    let v = r.json(&["status"]);
    assert_eq!(v["rows"][0]["label"]["ru"], "прерван", "{v}");
    assert_eq!(v["rows"][0]["attention_state"], "failed");
    assert_eq!(v["rows"][1]["attention_state"], "review");
    assert_eq!(v["rows"][2]["attention_state"], "asking");
    assert_eq!(
        v["badges"],
        json!({"waiting_count":2,"asking_count":1,"failed_count":1,"review_unseen_count":1,"unread_inbox_count":3,"total_attention":3,"outside_set_waiting":0})
    );
    assert_eq!(v["badges"], json!(s.snapshot().unwrap().1));
    assert_eq!(v, r.mcp("vibe_agents_status", json!({})));
    assert!(!v.to_string().contains(&s.endpoint().unwrap().token));
    let q = AgentId::from("tab:qwen");
    s.update(|e, now| {
        e.record_cancel_intent(&q, now);
        e.tick(now + 501)
    })
    .unwrap();
    assert_eq!(r.json(&["status"])["rows"][2]["attention_state"], "unknown");
    s.update(|e, now| {
        let mut records = Records::default();
        for f in Scanner::default().feed(b"\x1b]7501;state=done\x07", false) {
            records.apply(f, now + 502, e, &q, "private-launch")
        }
    })
    .unwrap();
    let settled = r.json(&["status"]);
    assert_eq!(settled["rows"][2]["attention_state"], "idle");
    assert_eq!(settled["badges"]["unread_inbox_count"], 2);
    assert_eq!(settled, r.mcp("vibe_agents_status", json!({})));
    let event = v["inbox"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["agent_id"] == "tab:codex")
        .unwrap()["event_id"]
        .as_str()
        .unwrap();
    let read = r.mcp("vibe_agents_mark", json!({"action":"read","id":event}));
    assert_eq!(read["badges"]["unread_inbox_count"], 1);
    assert_eq!(read["rows"][1]["checked"], false);
    assert_eq!(read, r.json(&["status"]));
    let checked = r.json(&["mark", "check", "tab:codex"]);
    assert_eq!(checked["rows"][1]["checked"], true);
    s.tick().unwrap();
    assert_eq!(checked, r.mcp("vibe_agents_status", json!({})));
    assert_eq!(
        r.json(&["mark", "unread", event])["badges"]["unread_inbox_count"],
        2
    );
    assert_eq!(
        r.json(&["mark", "snooze", event, "--minutes", "2"])["badges"]["unread_inbox_count"],
        1
    );
    assert_eq!(
        r.json(&["mark", "clear", event])["inbox"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
#[test]
fn consent_foreign_bytes_and_private_qwen() {
    let r = Rig::new();
    let path = r.root().join("home/.claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = r#"{ "hooks": { "Stop": [ {"hooks":[{"type":"command","command":"foreign"}]} ] }, "other": 123 }"#;
    fs::write(&path, old).unwrap();
    let plan = r.json(&["hooks", "plan", "--agents", "claude,qwen"]);
    assert_eq!(
        plan,
        r.json(&["hooks", "install", "--agents", "claude,qwen", "--dry-run"])
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    let q = r.root().join("state/qwen-settings.json");
    assert_eq!(plan["QWEN_CODE_SYSTEM_SETTINGS_PATH"], json!(q));
    assert!(!q.exists());
    r.apply_hooks("install", "claude,qwen");
    assert!(fs::read_to_string(&q).unwrap().contains("hook-emit qwen"));
    assert!(fs::read_to_string(&path).unwrap().contains("foreign"));
    r.apply_hooks("refresh", "claude,qwen");
    assert_eq!(
        r.json(&["hooks", "status"]),
        r.mcp("vibe_agents_hooks_status", json!({}))
    );
    r.apply_hooks("remove", "claude,qwen");
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    assert!(!r.root().join("work/.qwen").exists());
    assert!(!r.root().join("home/.qwen").exists());
}
#[test]
fn concurrent_clients_preserve_both_edits_and_queue_sync() {
    let r = Rig::new();
    let mut service =
        AgentsService::held(r.root().join("state"), [Claude, Qwen].map(owner)).unwrap();
    service.open().unwrap();
    for p in [Claude, Qwen] {
        r.emit(
            &service,
            p,
            json!({"hook_event_name":"PermissionRequest", "session_id":"root"}),
        );
    }
    // Hook emission can finish before the server ingests both requests.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while service.snapshot().unwrap().1.unread_inbox_count != 2 {
        assert!(std::time::Instant::now() < deadline, "hooks not ingested");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let state = r.json(&["status"]);
    let items = state["inbox"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    std::thread::scope(|scope| {
        for item in items {
            let id = item["event_id"].as_str().unwrap();
            let rig = &r;
            scope.spawn(move || rig.json(&["mark", "read", id]));
        }
        service.tick().unwrap();
    });
    service.tick().unwrap();
    assert_eq!(service.snapshot().unwrap().1.unread_inbox_count, 0);
    let batch = service
        .sync("local".into(), |sync, now| sync.take_batch(now + 101))
        .unwrap();
    assert_eq!(batch.len(), 2);
    assert!(batch.iter().all(|patch| patch.read_at_ms.is_some()));
}

#[cfg(unix)]
#[test]
fn read_only_feedback() {
    use std::os::unix::fs::PermissionsExt;
    let r = Rig::new();
    let path = r.root().join("home/.codex/hooks.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{}").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    let plan = r.json(&["hooks", "install", "--agents", "codex", "--dry-run"]);
    let o = r
        .cmd()
        .args([
            "agents",
            "hooks",
            "install",
            "--agents",
            "codex",
            "--apply",
            plan["plan_hash"].as_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!o.status.success());
    let v: Value = serde_json::from_slice(&o.stderr).unwrap_or_else(|e| panic!("{e}: {o:?}"));
    assert_eq!(v["ok"], false);
    assert!(v["error"].to_string().to_lowercase().contains("permission"));
    assert_eq!(fs::read_to_string(path).unwrap(), "{}");
}

#[cfg(unix)]
#[test]
fn local_catalog_and_sets_round_trip() {
    use std::os::unix::fs::PermissionsExt;
    let r = Rig::new();
    let bin = r.root().join("bin");
    fs::create_dir(&bin).unwrap();
    for name in Tier1Agent::ALL
        .map(|a| a.slug())
        .into_iter()
        .chain(["gh", "glab", "git"])
    {
        let p = bin.join(name);
        fs::write(&p, "#!/bin/sh\nprintf '3.2.1 --model\\n'\n").unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut service = AgentsService::held(r.root().join("state"), [owner(Qwen)]).unwrap();
    service.open().unwrap();
    r.emit(
        &service,
        Qwen,
        json!({"hook_event_name":"PermissionRequest","session_id":"root"}),
    );
    assert_eq!(
        r.json(&["new", "--agent", "qwen", "--dry-run"])["dryRun"],
        true
    );
    for name in ["ls", "preflight"] {
        let result = r.json(&[name]);
        assert_eq!(result["agents"].as_array().unwrap().len(), 7);
        let m = r.mcp(&format!("vibe_agents_{name}"), json!({}));
        assert_eq!(m["agents"].as_array().unwrap().len(), 7);
        assert!(!m.to_string().contains("private-launch"));
    }
    r.json(&["set", "new", "Review"]);
    r.json(&["set", "add", "set-1", "tab:qwen", "--host", "local"]);
    let before = r.json(&["set", "ls"]);
    assert_eq!(before["sets"][1]["members"].as_array().unwrap().len(), 1);
    assert_eq!(before, r.mcp("vibe_agents_sets", json!({})));
    assert!(
        !r.cmd()
            .args([
                "agents", "set", "rm", "set-1", "tab:qwen", "--host", "other"
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(r.json(&["set", "ls"]), before);
    r.json(&["set", "mv", "set-1", "tab:qwen", "0"]);
    r.json(&["set", "rm", "set-1", "tab:qwen"]);
    r.json(&["set", "rename", "set-1", "Done"]);
    assert_eq!(
        r.json(&["set", "delete", "set-1"])["sets"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

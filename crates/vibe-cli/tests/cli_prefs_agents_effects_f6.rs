#![deny(unsafe_code)]
use serde_json::Value;
#[cfg(unix)]
use serde_json::json;
use std::{fs, path::PathBuf, process::Command};
#[cfg(unix)]
use std::{
    io::Write,
    os::unix::fs::PermissionsExt,
    process::{Child, Stdio},
    time::{Duration, Instant},
};
use vibe_mcp::catalog::{Catalog, Edit, Transport};

struct Host {
    home: tempfile::TempDir,
    state: PathBuf,
}
#[cfg(unix)]
struct Daemon(Child);
#[cfg(unix)]
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Host {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state");
        fs::create_dir(&state).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
        Self { home, state }
    }
    fn cli(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        let home = self.home.path();
        c.current_dir(home)
            .env("HOME", home)
            .env("VIBE_SETTINGS", home.join("settings"))
            .env("VIBE_AGENTS_STATE_DIR", &self.state)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_RUNTIME_SOURCE")
            .env_remove("VIBE_AGENT_SESSION_ID")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .args(args);
        c
    }
    fn run(&self, args: &[&str]) -> Vec<u8> {
        let out = self.cli(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        out.stdout
    }
    fn set(&self, key: &str, v: &str) {
        self.run(&["prefs", "set", &format!("agents.mcp.{key}"), v]);
    }
    fn sync(&self) -> Catalog {
        self.run(&["agents", "mcp", "sync"]);
        Catalog::access(&self.state, None).unwrap()
    }
    #[cfg(unix)]
    fn start(&self) -> Daemon {
        let mut d = Daemon(self.cli(&["agents", "daemon"]).spawn().unwrap());
        let until = Instant::now() + Duration::from_secs(10);
        while !self.state.join("runtime/runtime.json").exists() {
            assert!(d.0.try_wait().unwrap().is_none() && Instant::now() < until);
            std::thread::sleep(Duration::from_millis(20));
        }
        d
    }
    #[cfg(unix)]
    fn list(&self, agent: &str, workspace: &str) -> Value {
        let mut c = self
            .cli(&[
                "agents",
                "mcp",
                "connect",
                "--id",
                "demo",
                "--agent",
                agent,
                "--workspace",
                workspace,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin
            .take()
            .unwrap()
            .write_all(
                br#"{"id":1,"method":"initialize"}
{"method":"notifications/initialized"}
{"id":2,"method":"tools/list"}
"#,
            )
            .unwrap();
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let frames: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
            .into_iter()
            .map(Result::unwrap)
            .collect();
        assert_eq!(frames.len(), 2, "{frames:?}");
        frames[1]["result"]["tools"].clone()
    }
    #[cfg(unix)]
    fn command(&self, tool: &str) {
        let script = self.home.path().join(tool);
        fs::write(
            &script,
            format!(
                r#"while read -r line; do
case "$line" in
*notifications*) ;;
*initialize*) printf '%s\n' '{{"id":1,"result":{{"capabilities":{{}}}}}}' ;;
*tools/list*) printf '%s\n' '{{"id":2,"result":{{"tools":[{{"name":"{tool}"}}]}}}}' ;;
esac
done"#
            ),
        )
        .unwrap();
        self.set(
            "command_launch_details",
            &format!("{{program='/bin/sh',args=['{}']}}", script.display()),
        );
    }
}
const COMMAND: &str = "{name='demo',transport='command'}";
// witness: SET-MCP-COMMAND-LAUNCH-DETAILS
// witness: SET-MCP-SHARED-PROCESS
// witness: SET-MCP-PER-AGENT-ENABLEMENT
// witness: SET-MCP-WORKSPACE-SCOPE
#[cfg(unix)]
#[test]
fn listener_and_live_updates() {
    let h = Host::new();
    h.command("first");
    h.set("server_name_and_transport", COMMAND);
    h.set("shared_process", "false");
    h.set("per_agent_enablement", "['blocked']");
    h.set(
        "workspace_scope",
        "{default_for_future=false,enabled=['a']}",
    );
    let mut daemon = h.start();
    assert_eq!(h.list("pi", "a"), json!([{"name":"first"}]));
    assert_eq!(h.list("blocked", "a"), json!([]));
    assert_eq!(h.list("pi", "b"), json!([]));
    let action = |w, a| h.sync().launch(w, a).unwrap()["mcpServers"]["demo"]["args"][2].clone();
    assert_eq!(action("a", "pi"), "exec");
    h.command("second");
    h.set("shared_process", "true");
    h.set("per_agent_enablement", "['pi']");
    h.set(
        "workspace_scope",
        "{default_for_future=true,disabled=['a']}",
    );
    assert_eq!(action("b", "blocked"), "connect");
    assert_eq!(h.list("blocked", "b"), json!([{"name":"second"}]));
    assert_eq!(h.list("blocked", "a"), json!([]));
    assert_eq!(h.list("pi", "b"), json!([]));
    h.run(&["agents", "daemon", "--stop"]);
    assert!(daemon.0.wait().unwrap().success());
}

// witness: SET-MCP-SERVER-NAME-AND-TRANSPORT
// witness: SET-MCP-HTTP-CONNECTION-DETAILS
#[test]
fn change_transport_preserves_bindings() {
    let h = Host::new();
    h.set("command_launch_details", "{program=\"tool\"}");
    assert!(h.sync().entries.is_empty());
    h.set("server_name_and_transport", COMMAND);
    let c = h.sync();
    let mut entry = c.entries["demo"].clone();
    assert!(matches!(entry.transport, Transport::Command { .. }));
    entry.credential_refs.insert("KEY".into(), "opaque".into());
    Catalog::access(
        &h.state,
        Some((c.revision, Edit::Set("demo".into(), entry))),
    )
    .unwrap();
    h.set(
        "server_name_and_transport",
        "{name='demo',transport='http'}",
    );
    for url in [
        "http://127.0.0.1:8080/mcp",
        "https://one.invalid/api",
        "https://two.invalid/api",
    ] {
        h.set("http_connection_details", &format!("{{url='{url}'}}"));
        let c = h.sync();
        let entry = &c.entries["demo"];
        assert!(matches!(&entry.transport,Transport::Http{url:u} if u==url));
        assert_eq!(entry.credential_refs["KEY"], "opaque");
        assert_eq!(h.sync().revision, c.revision);
    }
}

// witness: SET-MCP-AGENT-FILE-SYNC-CONSENT
#[test]
fn file_consent() {
    let h = Host::new();
    h.set("command_launch_details", "{program=\"tool\"}");
    h.set("server_name_and_transport", COMMAND);
    fs::remove_dir(&h.state).unwrap();
    h.set("agent_file_sync_consent", "{pi=false}");
    let mut args = vec![
        "agents",
        "mcp",
        "sync-file",
        "--agent",
        "pi",
        "--workspace",
        "a",
    ];
    let preview: Value = serde_json::from_slice(&h.run(&args)).unwrap();
    args.extend(["--digest", preview["digest"].as_str().unwrap()]);
    let file = h.state.join("file-pi/servers.json");
    let out = h.cli(&args).output().unwrap();
    assert!(
        !out.status.success()
            && String::from_utf8_lossy(&out.stderr).contains("file sync disabled"),
        "{out:?}"
    );
    assert!(!file.exists());
    h.set("agent_file_sync_consent", "{pi=true}");
    args[7] = "--apply";
    args[8] = "stale";
    assert!(!h.cli(&args).output().unwrap().status.success());
    assert!(!file.exists());
    args[8] = preview["digest"].as_str().unwrap();
    h.run(&args);
    let actual: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(actual["mcpServers"], preview["mcpServers"]);
    assert_eq!(actual["mcpServers"]["demo"]["command"], "vibe");
}

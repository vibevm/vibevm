#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};
use vibe_agents::{
    accounts::placement::Placement,
    browser::session::chromium,
    orchestration::{self, Actor, Engine, Host, Launch, Policy},
    remote::{
        hosts::active_runtime,
        ssh::Reconnect,
        wsl_vm::{Discovery, ordered},
    },
    sessions::history::agents_at,
};
use vibe_mcp::catalog::{Ledger, settings::ServerSettings};
use vibe_wt::{WtEnv, forge::auth::remote};

struct Prefs(tempfile::TempDir);
impl Prefs {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("project")).unwrap();
        Self(root)
    }
    fn host(&self) -> PathBuf {
        self.0.path().join("settings/settings.toml")
    }
    fn save(&self, key: &str, value: &str) {
        let root = self.0.path();
        let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(["prefs", "set", &format!("agents.{key}"), value])
            .current_dir(root.join("project"))
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(out.status.success(), "{key}={value}: {out:?}");
    }
}
impl Prefs {
    fn settings(&self) -> Value {
        serde_json::to_value(agents_at(&self.host()).unwrap()).unwrap()
    }
}

#[test]
fn account_switching() {
    let p = Prefs::new();
    for (mode, expected) in [("restart", true), ("keep", false)] {
        p.save("accounts.claude_switch_running_sessions", mode);
        // SET-ACCOUNTS-CLAUDE-SWITCH-RUNNING-SESSIONS
        assert_eq!(
            Placement::read(&p.host()).switch("claude").restart(false),
            expected
        );
    }
    for (mode, expected) in [("restart", true), ("keep", false)] {
        p.save("accounts.antigravity_switch_running_sessions", mode);
        // SET-ACCOUNTS-ANTIGRAVITY-SWITCH-RUNNING-SESSIONS
        assert_eq!(
            Placement::read(&p.host())
                .switch("antigravity")
                .restart(false),
            expected
        );
    }
}

#[test]
fn account_runtime() {
    let p = Prefs::new();
    let installed = ["Debian".into(), "Ubuntu".into()];
    let runtime = || {
        Placement::read(&p.host())
            .windows(true, &installed)
            .unwrap()
    };
    for (location, expected) in [("host", None), ("wsl", Some("Debian"))] {
        p.save("accounts.windows_location", location);
        // SET-ACCOUNTS-WINDOWS-LOCATION
        assert_eq!(runtime(), expected);
    }
    for distro in ["Debian", "Ubuntu"] {
        p.save("accounts.windows_wsl_distro", distro);
        // SET-ACCOUNTS-WINDOWS-WSL-DISTRO
        assert_eq!(runtime(), Some(distro));
    }
}

#[test]
fn launch_routing() {
    let p = Prefs::new();
    for enabled in [true, false] {
        p.save("hosts.ssh_reconnect_on_launch", &enabled.to_string());
        // SET-SSH-RECONNECT-ON-LAUNCH
        assert_eq!(
            Reconnect::default().startup(&p.settings()),
            enabled.then_some(0)
        );
        p.save("wsl.hosts_enabled", &enabled.to_string());
        let plan = Discovery::default()
            .startup(&p.settings(), true, Some(true), p.0.path().into())
            .unwrap();
        // SET-WSL-HOSTS-ENABLED
        assert_eq!(plan.is_some(), enabled);
    }
    for distro in ["Ubuntu", "Debian"] {
        p.save("wsl.windows_terminal_distro", distro);
        // SET-WSL-WINDOWS-TERMINAL-DISTRO
        assert_eq!(
            ordered(b"Debian\nUbuntu\n", None, &p.settings()).unwrap()[0],
            distro
        );
    }
    let hosts = ["a".into(), "b".into()].into();
    for host in ["a", "b"] {
        p.save("remote.active_runtime_environment", host);
        let mut selected = None;
        active_runtime(&p.host(), &hosts, &mut selected, false).unwrap();
        // SET-REMOTE-ACTIVE-RUNTIME-ENVIRONMENT
        assert_eq!(selected.as_deref(), Some(host));
    }
}

#[test]
fn forge_api() {
    let p = Prefs::new();
    let env = WtEnv {
        vibe_settings: Some(p.0.path().join("settings")),
        ..Default::default()
    };
    for path in ["one", "two"] {
        p.save(
            "integrations.gitea_url",
            &format!("https://forge.example/{path}"),
        );
        let project = remote("https://forge.example/org/repo.git", &env).unwrap();
        // SET-INTEGRATIONS-GITEA-URL
        assert_eq!(project.api_url().path(), format!("/{path}/api/v1"));
    }
}

#[test]
fn browser_executable() {
    let p = Prefs::new();
    if std::env::var_os("BROWSER_PREFS_CHILD").is_none() {
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "browser_executable", "--nocapture"])
            .env("BROWSER_PREFS_CHILD", "1")
            .env_remove("VIBE_BROWSER_CHROMIUM_BINARY_PATH")
            .current_dir(p.0.path())
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return;
    }
    for binary in [
        std::env::current_exe().unwrap(),
        PathBuf::from(env!("CARGO_BIN_EXE_vibe")),
    ] {
        p.save("browser.chromium_binary_path", binary.to_str().unwrap());
        let cmd = chromium(&p.host()).unwrap().unwrap();
        // SET-BROWSER-CHROMIUM-BINARY-PATH
        assert_eq!(cmd.get_program(), binary);
    }
}

fn server(p: &Prefs) -> ServerSettings {
    serde_json::from_value(p.settings()["mcp"].clone()).unwrap()
}
fn state() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }
    dir
}
fn configured() -> Prefs {
    let p = Prefs::new();
    p.save(
        "mcp.server_name_and_transport",
        "{name='helper',transport='command'}",
    );
    p.save("mcp.command_launch_details", "{program='tool'}");
    p
}
#[test]
fn server_launch_filter() {
    let p = configured();
    let visible = || {
        let dir = state();
        let catalog = server(&p).register(dir.path(), "work", 0).unwrap();
        catalog
            .launch("work", "codex")
            .unwrap()
            .to_string()
            .contains("helper")
    };
    for (list, expected) in [("['codex']", false), ("['claude']", true)] {
        p.save("mcp.per_agent_enablement", list);
        // SET-MCP-PER-AGENT-ENABLEMENT
        assert_eq!(visible(), expected);
    }
    for (workspace, expected) in [("other", false), ("work", true)] {
        p.save(
            "mcp.workspace_scope",
            &format!("{{default_for_future=false,enabled=['{workspace}'],disabled=[]}}"),
        );
        // SET-MCP-WORKSPACE-SCOPE
        assert_eq!(visible(), expected);
    }
}
#[test]
fn sync_consent() {
    let p = configured();
    for enabled in [false, true] {
        p.save(
            "mcp.agent_file_sync_consent",
            &format!("{{codex={enabled}}}"),
        );
        let dir = state();
        let mut current = json!({});
        let desired = BTreeMap::from([("helper".into(), json!(1))]);
        let digest = Ledger::default().plan(&current, desired.clone()).unwrap().0;
        let result = server(&p).sync_for("codex", dir.path(), &mut current, desired, &digest);
        // SET-MCP-AGENT-FILE-SYNC-CONSENT
        assert_eq!(result.is_ok(), enabled, "{result:?}");
        assert_eq!(current.get("helper").is_some(), enabled);
    }
}

struct TestHost(bool);
impl Host for TestHost {
    fn launch(&self, id: &str, _: &str, _: &Value) -> orchestration::Result<Launch> {
        if self.0 {
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        Ok(Launch {
            session: format!("session_{id}"),
            incarnation: id.into(),
            flags: None,
        })
    }
    fn stop(&self, _: &str, _: &str) -> Vec<bool> {
        vec![true]
    }
}
const MANAGER: Actor = Actor {
    session: "manager",
    person: false,
};
fn engine(p: &Prefs, key: &str, value: &str, slow: bool) -> Engine {
    p.save(&format!("orchestration.{key}"), value);
    let mut e = Engine::memory().unwrap();
    e.policy = Policy::from_settings(&p.settings()["orchestration"]);
    e.host = Box::new(TestHost(slow));
    e.call(
        MANAGER,
        "run_create",
        &json!({"request":"init","objective":"review"}),
    )
    .unwrap();
    e
}
fn start(e: &Engine, actor: Actor) -> orchestration::Result<Value> {
    e.call(
        actor,
        "worker_start",
        &json!({"request":actor.session,"spec":"review"}),
    )
}
fn child(receipt: &Value) -> Actor<'_> {
    Actor {
        session: receipt["session"].as_str().unwrap(),
        person: false,
    }
}
#[test]
fn boot_deadline() {
    let p = Prefs::new();
    for (timeout, late) in [("40", true), ("600000", false)] {
        let e = engine(&p, "worker_boot_timeout", timeout, true);
        let result = start(&e, MANAGER);
        // SET-ORCHESTRATION-WORKER-BOOT-TIMEOUT
        assert_eq!(
            result.err().map(|e| e.to_string()),
            late.then(|| "worker_boot_timeout".into())
        );
    }
}
#[test]
fn nesting() {
    let p = Prefs::new();
    for (limit, blocked) in [("1", true), ("2", false)] {
        let e = engine(&p, "worker_nesting_limit", limit, false);
        let receipt = start(&e, MANAGER).unwrap();
        let result = start(&e, child(&receipt));
        // SET-ORCHESTRATION-WORKER-NESTING-LIMIT
        assert_eq!(
            result.err().map(|e| e.to_string()),
            blocked.then(|| "depth_limit".into())
        );
    }
}
#[test]
fn approve_prompt() {
    let p = Prefs::new();
    for enabled in [true, false] {
        let e = engine(&p, "coordinator_approvals", &enabled.to_string(), false);
        let receipt = start(&e, MANAGER).unwrap();
        let mut args = json!({"request":"prompt","dispatch":receipt["dispatch"],"prompt":"action"});
        e.call(child(&receipt), "prompt", &args).unwrap();
        args["request"] = json!("decision");
        args["reason"] = json!("reviewed");
        let result = e.call(MANAGER, "approve", &args);
        // SET-ORCHESTRATION-COORDINATOR-APPROVALS
        if enabled {
            assert_eq!(result.unwrap()["status"], "approve")
        } else {
            assert_eq!(result.unwrap_err().to_string(), "forbidden")
        }
    }
}
#[test]
fn release_deadline() {
    let p = Prefs::new();
    for enabled in [false, true] {
        let e = engine(&p, "worker_auto_release", &enabled.to_string(), false);
        let receipt = start(&e, MANAGER).unwrap();
        let done = json!({"request":"done","dispatch":receipt["dispatch"],"task":receipt["task"],
            "type":"worker_done","outcome":"succeeded","subject":"finished","body":"reviewed"});
        e.call(child(&receipt), "send", &done).unwrap();
        let args = json!({"request":"ack","dispatch":receipt["dispatch"]});
        let result = e.call(MANAGER, "worker_ack", &args).unwrap();
        // SET-ORCHESTRATION-WORKER-AUTO-RELEASE
        assert_eq!(result["deadline"].is_number(), enabled);
    }
}

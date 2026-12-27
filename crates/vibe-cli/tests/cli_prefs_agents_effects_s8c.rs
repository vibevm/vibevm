#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command, time::Duration};
use vibe_agents::{
    Tier1Agent,
    accounts::{
        placement::Placement,
        rotation::{Account, LiveChat, Registry},
    },
    catalog::launch::platform,
};
use vibe_mcp::{
    catalog::Catalog,
    listener::{Abort, Request},
    pool::{Child, Pools},
};

fn isolated(name: &str) -> bool {
    if env::var_os("S8C_CHILD").is_some() {
        return false;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".vibe")).unwrap();
    if cfg!(windows) {
        fs::create_dir(root.join("state")).unwrap();
    }
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(project)
        .env("S8C_CHILD", "1")
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_RUNTIME_SOURCE")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{out:?}"
    );
    true
}
fn run(args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}
fn save(key: &str, value: &str) {
    run(&["prefs", "set", &format!("agents.{key}"), value])
}
fn tracked(data: &str) {
    fs::write(".vibe/settings.toml", format!("[agents]\n{data}\n")).unwrap()
}
fn local(data: &str) {
    fs::write(".vibe/settings.local.toml", format!("[agents]\n{data}\n")).unwrap()
}
fn prefs() -> Placement {
    Placement::for_workspace(&env::current_dir().unwrap())
}
fn account(id: &str) -> Account {
    Account {
        id: id.into(),
        label: id.into(),
        runtime: "local".into(),
        paused: false,
        subscription: true,
        authenticated_ms: 1,
        signed_out_ms: None,
        cooldown_ms: 0,
        windows: vec![],
    }
}
fn rotation(provider: &str, expected: bool, with_consent: bool) {
    let mut reg = Registry::new(provider, vec![account("a"), account("b")], "a").unwrap();
    assert!(reg.manual("b", 2));
    let chat = LiveChat {
        home: "a",
        live: true,
        turning: false,
        background: false,
        wake_pending: false,
    };
    assert_eq!(chat.release(&reg, reg.revision(), None), expected);
    assert_eq!(
        reg.take_terminal_policy().unwrap().restart(true),
        with_consent
    );
}
// witness: SET-ACCOUNTS-ANTIGRAVITY-SWITCH-RUNNING-SESSIONS
// witness: SET-ACCOUNTS-CLAUDE-SWITCH-RUNNING-SESSIONS
#[test]
fn running_sessions() {
    if isolated("running_sessions") {
        return;
    }
    for provider in ["antigravity", "claude"] {
        let key = format!("accounts.{provider}_switch_running_sessions");
        tracked(&format!("{key}='keep'"));
        for (value, release, consent) in [
            ("restart", true, true),
            ("keep", false, false),
            ("ask", false, true),
        ] {
            save(&key, value);
            rotation(provider, release, consent);
        }
        local(&format!("{key}='restart'"));
        rotation(provider, true, true);
    }
}
// witness: SET-ACCOUNTS-WINDOWS-LOCATION
// witness: SET-ACCOUNTS-WINDOWS-WSL-DISTRO
// witness: SET-AGENTS-WINDOWS-RUNTIME-DEFAULT
#[test]
fn windows_placement() {
    if isolated("windows_placement") {
        return;
    }
    tracked(
        "windows_runtime_default={kind='host'}\naccounts.windows_location='host'\naccounts.windows_wsl_distro='Bogus'",
    );
    let installed = ["Debian".into(), "Ubuntu".into()];
    let target = || platform::target(&prefs(), Tier1Agent::Codex, true, &installed).unwrap();
    save("windows_runtime_default", "{kind='host'}");
    assert_eq!(target(), None);
    save("windows_runtime_default", "{kind='wsl',distro='Ubuntu'}");
    assert_eq!(target(), Some("Ubuntu"));
    save("accounts.windows_location", "host");
    assert_eq!(target(), None);
    save("accounts.windows_location", "wsl");
    assert_eq!(target(), Some("Ubuntu"));
    for name in ["Debian", "Ubuntu"] {
        save("accounts.windows_wsl_distro", name);
        assert_eq!(target(), Some(name));
    }
    assert_eq!(
        platform::target(&prefs(), Tier1Agent::Codex, false, &installed),
        Ok(None)
    );
    local("accounts.windows_wsl_distro='Debian'\nwindows_runtime_default={kind='host'}");
    assert_eq!(target(), Some("Debian"));
    assert_eq!(
        platform::target(&prefs(), Tier1Agent::Pi, true, &installed),
        Ok(None)
    );
    local("accounts.windows_location='host'");
    assert_eq!(target(), None);
}
// witness: SET-AGENTS-CODEX-SESSION-SOURCE-HOME
#[test]
fn codex_source() {
    if isolated("codex_source") {
        return;
    }
    tracked("codex_session_source_home={host='relative'}");
    let cwd = env::current_dir().unwrap();
    for name in ["one", "two"] {
        let source = cwd.join(name);
        fs::create_dir_all(source.join("sessions")).unwrap();
        save(
            "codex_session_source_home",
            &format!("{{host={},wsl={{Debian='/home/{name}'}}}}", json!(source)),
        );
        assert_eq!(prefs().session_source(&[], &cwd).unwrap(), source);
    }
    local("codex_session_source_home={host='relative'}");
    assert!(prefs().host_source(&cwd).is_err());
    local("accounts.windows_location='wsl'");
    let resolved = prefs().session_source(&["Debian".into()], &cwd).unwrap();
    assert_eq!(resolved, Path::new(r"\\wsl.localhost\Debian\home\two"));
}
struct Server;
impl Child for Server {
    fn exchange(&mut self, _: &Value, _: &Abort) -> anyhow::Result<Value> {
        Ok(json!({"result":{}}))
    }
    fn stop(&mut self, _: Duration) {}
}
// witness: SET-MCP-SHARED-PROCESS
#[test]
fn command_processes() {
    if isolated("command_processes") {
        return;
    }
    save(
        "mcp.server_name_and_transport",
        "{name='demo',transport='command'}",
    );
    save("mcp.command_launch_details", "{program='tool'}");
    for (flag, other, expected) in [("true", "false", 1), ("false", "true", 2)] {
        tracked(&format!("mcp.shared_process={other}"));
        local(&format!("mcp.shared_process={other}"));
        save("mcp.shared_process", flag);
        run(&["agents", "mcp", "sync"]);
        let catalog = Catalog::access(
            Path::new(&env::var_os("VIBE_AGENTS_STATE_DIR").unwrap()),
            None,
        )
        .unwrap();
        let mut pools = Pools::default();
        let mut starts = 0;
        let clients =
            ["a", "b", "a"].map(|workspace| pools.acquire(&catalog, "demo", Some(workspace)));
        for client in &clients {
            let mut pool = client.lock().unwrap();
            pool.configure(Some([1; 32]));
            let reply = pool.request(
                Request {
                    body: json!({"method":"initialize","id":1}),
                    path: "/".into(),
                    session: None,
                    delete: false,
                    abort: Abort::default(),
                },
                || {
                    starts += 1;
                    Ok(Box::new(Server))
                },
            );
            assert_eq!(reply.status, 200);
        }
        assert_eq!(starts, expected);
    }
}

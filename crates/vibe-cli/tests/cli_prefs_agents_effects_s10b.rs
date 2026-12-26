#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};
use vibe_agents::{
    Tier1Agent::Codex,
    browser::{
        self,
        gate::{Agent, Caller, Class},
        session,
    },
    catalog::preflight::Search,
    daemon::admission::Limit,
    launch_seam::LocalProcessExecutor,
    runtime::bridge::Bridge,
    transfer::presets::{Kind, Presets},
};

const VIBE: &str = env!("CARGO_BIN_EXE_vibe");

// Run the CLI and its consumers under the same isolated home and checkout.
fn isolated(run: impl FnOnce()) {
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    if env::var("S10B_CHILD").as_deref() == Ok(name) {
        run();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".vibe")).unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(project)
        .env("S10B_CHILD", name)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_AGENTS_STATE_DIR", root.join("settings/agents/state"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{out:?}"
    );
}
fn set(layer: &str, key: &str, value: &str) -> Output {
    Command::new(VIBE)
        .args([
            "prefs",
            "set",
            "--layer",
            layer,
            &format!("agents.{key}"),
            value,
        ])
        .output()
        .unwrap()
}
fn save(layer: &str, key: &str, value: &str) {
    let out = set(layer, key, value);
    assert!(out.status.success(), "{key}={value}: {out:?}");
}
fn state() -> PathBuf {
    env::var_os("VIBE_AGENTS_STATE_DIR").unwrap().into()
}
fn bridge() -> Bridge {
    fs::create_dir_all(state()).unwrap();
    Bridge::new_with_state(&state(), "owner", Limit::resolve(None).unwrap()).unwrap()
}
fn rpc(b: &mut Bridge, method: &str, params: Value) -> Value {
    b.dispatch(
        serde_json::from_value(
            json!({"id":"witness","authToken":"owner","method":method,"params":params}),
        )
        .unwrap(),
    )
}

// witness: SET-AGENTS-COMMAND-OVERRIDE
#[test]
fn command_override() {
    isolated(|| {
        let cwd = env::current_dir().unwrap();
        for name in ["first", "second"] {
            let bin = cwd.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            // Preserve executable permissions even if the build and temp dirs are on different volumes.
            if fs::hard_link(VIBE, &bin).is_err() {
                fs::copy(VIBE, &bin).unwrap();
            }
            save(
                "L1",
                "command_override",
                &format!("{{codex={:?}}}", bin.to_str().unwrap()),
            );
            let check = Search::local().check(&LocalProcessExecutor, &cwd, Codex);
            assert_eq!(check.executable, Some(bin));
        }
    });
}

// witness: SET-AGENTS-DEFAULT-AGENT
#[test]
fn default_agent() {
    isolated(|| {
        // Both provider launches run the local CLI's version command, never an installed agent.
        save(
            "L1",
            "command_override",
            &format!("{{codex={VIBE:?},claude={VIBE:?}}}"),
        );
        let mut b = bridge();
        for (provider, other) in [("codex", "claude"), ("claude", "codex")] {
            save("L1", "default_agent", provider);
            let denied = set("L3", "default_agent", other);
            assert!(!denied.status.success(), "{denied:?}");
            let row = rpc(
                &mut b,
                "pty.open",
                json!({"cwd":env::current_dir().unwrap(),"args":["--version"]}),
            );
            assert_eq!(row["result"]["provider"], provider, "{row}");
        }
    });
}

// witness: SET-BROWSER-AGENT-BROWSER-USE
#[test]
fn browser_use() {
    isolated(|| {
        let agent = Agent {
            name: "reader".into(),
            tree: env::current_dir()
                .unwrap()
                .canonicalize()
                .unwrap()
                .to_str()
                .unwrap()
                .into(),
            turn: 1,
        };
        for on in [false, true] {
            save("L1", "browser.agent_browser_use", &on.to_string());
            let out = Command::new(VIBE)
                .args(["agents", "browser", "policy"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            let policy: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(policy["result"]["agents_enabled"], on, "{policy}");
            let mut s = session::read(&state(), &agent.tree).unwrap();
            let result = s.gate.admit(
                Caller::Automation(&agent),
                &agent.tree,
                Class::Observe,
                "snapshot",
                None,
            );
            if on {
                result.unwrap()
            } else {
                assert!(matches!(result, Err(browser::Error::Disabled)));
            }
        }
    });
}

// witness: SET-QUICK-COMMANDS-LIST
#[test]
fn presets() {
    isolated(|| {
        let mut b = bridge();
        for (layer, text) in [("L1", "review"), ("L1", "explain"), ("L3", "summarize")] {
            save(
                layer,
                "presets",
                &format!(
                    r#"[{{slot="й",id="{text}",label="Quick",text="{text}",scope="global",kind="agent_prompt",enter=false}}]"#
                ),
            );
            let reply = rpc(&mut b, "presets.list", json!({}));
            let rows = reply["result"]
                .as_array()
                .unwrap_or_else(|| panic!("{reply}"));
            assert_eq!(rows.len(), if layer == "L3" { 2 } else { 1 });
            let list =
                Presets::from_canonical(serde_json::from_value(reply["result"].clone()).unwrap())
                    .unwrap();
            let selected = list.lookup('q', Kind::AgentPrompt, "project", &[]).unwrap();
            assert_eq!(selected.text, text);
        }
    });
}

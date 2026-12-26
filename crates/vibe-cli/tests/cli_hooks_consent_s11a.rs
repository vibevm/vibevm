#![deny(unsafe_code)]
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

fn agents(root: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .stdin(Stdio::null())
        .arg("agents")
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn bare_toggles_preserve_foreign_files_and_change_launch_plan() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let settings = root.join("settings/settings.toml");
    fs::create_dir(root.join("settings")).unwrap();
    fs::write(
        &settings,
        format!(
            "agents.hosts.default_host='prod-ssh'\nagents.command_override.codex={:?}\n",
            env!("CARGO_BIN_EXE_vibe")
        ),
    )
    .unwrap();
    let foreign = [
        (".claude/settings.json", "{}"),
        (".codex/config.toml", "# existing"),
    ];
    for (name, data) in foreign {
        let path = root.join(name);
        fs::create_dir(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    for (action, expected) in [("on", "granted"), ("off", "declined")] {
        agents(root, &["agent", "hooks", action]);
        let doc: toml::Table = toml::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        let status = agents(root, &["agent", "hooks", "status"]);
        for (name, data) in foreign {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), data);
        }
        for agent in vibe_agents::Tier1Agent::ALL {
            assert_eq!(
                doc["agents"]["hook_consent"][agent.slug()].as_str(),
                Some(expected)
            );
            assert_eq!(
                status["result"]["future_launch"][agent.slug()],
                action == "on"
            );
        }
        let plan = agents(
            root,
            &["new", "--agent", "codex", "--from", "current", "--dry-run"],
        );
        assert_eq!(plan["consented"], action == "on", "{plan}");
    }
}

#[test]
fn bare_toggles_do_not_create_foreign_configs() {
    let tmp = tempfile::tempdir().unwrap();
    for action in ["on", "off"] {
        agents(tmp.path(), &["agent", "hooks", action]);
        for name in [".claude", ".codex"] {
            assert!(!tmp.path().join(name).exists());
        }
    }
}

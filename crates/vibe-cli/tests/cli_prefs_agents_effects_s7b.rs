#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command, time::UNIX_EPOCH};
use vibe_agents::{
    accounts::{
        rotation::{Account, Registry},
        usage::Window,
    },
    daemon::admission::Limit,
    runtime::bridge::Bridge,
};

fn save(key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(["prefs", "set", &format!("agents.accounts.{key}"), value])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}: {out:?}");
}
fn status(b: &mut Bridge, method: &str) -> Value {
    let reply = b.dispatch(
        serde_json::from_value(
            json!({"id":"probe","authToken":"owner","method":method,"params":{"provider":"codex"}}),
        )
        .unwrap(),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
fn open(dir: &Path) -> Bridge {
    Bridge::new_with_state(dir, "owner", Limit::resolve(None).unwrap()).unwrap()
}
#[test]
fn saved_rotation_policy() {
    if env::var_os("S7B_CHILD").is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let out = Command::new(env::current_exe().unwrap())
            .args(["--exact", "saved_rotation_policy", "--nocapture"])
            .current_dir(tmp.path())
            .env("S7B_CHILD", "1")
            .env("HOME", tmp.path())
            .env("USERPROFILE", tmp.path())
            .env("VIBE_SETTINGS", tmp.path().join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return;
    }
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let reset = now + 600000;
    let accounts = ["source", "cold", "first", "second"].map(|id| Account {
        id: id.into(),
        label: id.into(),
        runtime: "local".into(),
        paused: false,
        subscription: true,
        authenticated_ms: 1,
        signed_out_ms: None,
        cooldown_ms: if id == "cold" { reset } else { 0 },
        windows: if id == "source" {
            vec![Window {
                name: "daily".into(),
                remaining: 0,
                measured_ms: now - 1000,
                fresh_until_ms: reset,
                reset_ms: Some(reset),
            }]
        } else {
            vec![]
        },
    });
    let reg = Registry::new("codex", accounts.into(), "source").unwrap();
    let seed = serde_json::to_vec(&json!([1,{"pools":{"codex":reg},"homes":{}}])).unwrap();
    for (automatic, order, paused, expected) in [
        (false, ["first", "second"], vec![], "source"),
        (true, ["first", "second"], vec![], "first"),
        (true, ["second", "first"], vec![], "second"),
        (true, ["second", "first"], vec!["second"], "first"),
        (true, ["second", "first"], vec!["first", "second"], "source"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("accounts.json"), &seed).unwrap();
        let mut b = open(tmp.path());
        save("automatic_switching", &automatic.to_string());
        save(
            "provider_order",
            &format!("{{codex = {:?}}}", ["cold", order[0], order[1]]),
        );
        save("paused_accounts", &format!("{{codex = {paused:?}}}"));
        if expected == "second" {
            status(&mut b, "accounts.usage");
        }
        let view = status(&mut b, "accounts.list");
        assert_eq!(view["active"], expected, "{view}");
        let source = view["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "source")
            .unwrap();
        assert_eq!(
            source["cooldown_ms"],
            if expected == "source" { 0 } else { reset }
        );
        if expected != "source" {
            drop(b);
            let disk: Value =
                serde_json::from_slice(&fs::read(tmp.path().join("accounts.json")).unwrap())
                    .unwrap();
            assert_eq!(disk[1]["pools"]["codex"]["active"], expected);
        }
    }
}

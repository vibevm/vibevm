#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{env, fs, process::Command};
use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};

fn save(key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(["prefs", "set", &format!("agents.{key}"), value])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}: {out:?}");
}

fn local(key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args([
            "prefs",
            "set",
            "--layer",
            "L3",
            &format!("agents.{key}"),
            value,
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}: {out:?}");
}

fn request(b: &mut Bridge, token: &str, method: &str, params: Value) -> Value {
    b.dispatch(
        serde_json::from_value(json!({
            "id":"probe", "authToken":token, "method":method, "params":params
        }))
        .unwrap(),
    )
}

fn call(b: &mut Bridge, method: &str, params: Value) -> Value {
    let reply = request(b, "owner", method, params);
    assert_eq!(reply["ok"], true, "{method}: {reply}");
    reply["result"].clone()
}

fn isolated(name: &str) -> Option<Bridge> {
    if env::var("S7D_CHILD").as_deref() != Ok(name) {
        let tmp = tempfile::tempdir().unwrap();
        let out = Command::new(env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .current_dir(tmp.path())
            .env("S7D_CHILD", name)
            .env("HOME", tmp.path())
            .env("USERPROFILE", tmp.path())
            .env("VIBE_SETTINGS", tmp.path().join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .env_remove("VIBE_SFTP_BINARY")
            .env_remove("VIBE_SSH_BINARY")
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return None;
    }
    let state = env::current_dir().unwrap().join("state");
    fs::create_dir(&state).unwrap();
    Some(Bridge::new_with_state(&state, "owner", Limit::resolve(None).unwrap()).unwrap())
}

#[test]
fn emulator_picker() {
    let Some(mut b) = isolated("emulator_picker") else {
        return;
    };
    let method = "remote.emulator.plan";
    let workspace = env::current_dir().unwrap();
    let params = json!({"workspace":workspace,"avds":"phone\ntablet\n", "recent":"tablet"});
    let sdk = workspace.join("sdk");
    let other = workspace.join("other");
    for root in [&sdk, &other] {
        for bin in ["emulator/emulator", "platform-tools/adb"] {
            let path = root.join(format!("{bin}{}", env::consts::EXE_SUFFIX));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
    }
    // Host-scoped keys are saved at L1. Replay the same product-written
    // document at each checkout layer to isolate reader behavior.
    save("mobile.emulator_android_sdk_path", other.to_str().unwrap());
    save("mobile.emulator_enabled", "true");
    fs::create_dir_all(".vibe").unwrap();
    fs::copy("settings/settings.toml", ".vibe/settings.toml").unwrap();
    save("mobile.emulator_android_sdk_path", sdk.to_str().unwrap());
    save("mobile.emulator_enabled", "false");
    assert_eq!(
        request(&mut b, "owner", method, params.clone())["error"]["code"],
        "disabled"
    );
    save("mobile.emulator_enabled", "true");
    let plan = call(&mut b, method, params.clone());
    assert!(std::path::Path::new(plan["program"].as_str().unwrap()).starts_with(&sdk));
    save("mobile.emulator_enabled", "false");
    fs::copy(".vibe/settings.toml", ".vibe/settings.local.toml").unwrap();
    local("mobile.emulator_device_picker", "specific");
    for device in ["phone", "tablet"] {
        local("mobile.emulator_default_device", device);
        let plan = call(&mut b, method, params.clone());
        assert_eq!(plan["selected"], device);
        assert!(std::path::Path::new(plan["program"].as_str().unwrap()).starts_with(&other));
    }
    save("mobile.emulator_enabled", "true");
    fs::remove_file(".vibe/settings.local.toml").unwrap();
    save("mobile.emulator_default_device", "phone");
    assert_eq!(
        request(&mut b, "wrong", method, params.clone())["ok"],
        false
    );
    for (picker, selected) in [
        ("specific", json!("phone")),
        ("ask", Value::Null),
        ("last-used", json!("tablet")),
    ] {
        local("mobile.emulator_device_picker", picker);
        let local = vibe_agents::sessions::history::agents_at(std::path::Path::new(
            ".vibe/settings.local.toml",
        ))
        .unwrap();
        assert_eq!(
            local["mobile"]["emulator_device_picker"].as_str(),
            Some(picker)
        );
        assert_eq!(
            local["mobile"]["emulator_default_device"].as_str(),
            Some("phone")
        );
        let plan = call(&mut b, method, params.clone());
        assert_eq!(plan["args"], json!(["-list-avds"]));
        assert_eq!(
            plan["program"],
            json!(
                sdk.join("emulator")
                    .join(format!("emulator{}", env::consts::EXE_SUFFIX))
            )
        );
        assert_eq!(plan["selected"], selected);
    }
}

#[test]
fn ssh_startup_and_sftp() {
    let Some(mut b) = isolated("ssh_startup_and_sftp") else {
        return;
    };
    let host = "lab.example:2222";
    let target = json!({"host":host,"mode":"sftp"});
    assert_eq!(
        request(&mut b, "owner", "remote.ssh.plan", target.clone())["ok"],
        false
    );
    call(&mut b, "remote.hosts.add", json!({"host":host}));
    for (enabled, binary) in [(false, "sftp-one"), (true, "sftp-two")] {
        save("hosts.ssh_reconnect_on_launch", &enabled.to_string());
        let startup = call(&mut b, "remote.ssh.startup", json!({}));
        assert_eq!(startup["delay_secs"], json!(enabled.then_some(0)));
        assert_eq!(
            startup["hosts"],
            if enabled { json!([host]) } else { json!([]) }
        );
        let path = env::current_dir().unwrap().join(binary);
        save("ssh.native_sftp_binary", path.to_str().unwrap());
        let plan = call(&mut b, "remote.ssh.plan", target.clone());
        assert_eq!(plan["program"], json!(path));
        assert!(
            plan["args"]
                .as_array()
                .unwrap()
                .windows(2)
                .any(|a| a[0] == "-P" && a[1] == "2222")
        );
        assert_ne!(
            call(&mut b, "remote.ssh.plan", json!({"host":host}))["program"],
            plan["program"]
        );
    }
}

#[test]
fn wsl_startup_gates() {
    let Some(mut b) = isolated("wsl_startup_gates") else {
        return;
    };
    for (hosts, connect) in [(false, true), (true, false), (true, true)] {
        save("wsl.hosts_enabled", &hosts.to_string());
        save("wsl.host_connect_on_launch", &connect.to_string());
        let plan = call(
            &mut b,
            "remote.wsl.startup",
            json!({"windows":true,"installed":true}),
        );
        if !hosts || !connect {
            assert_eq!(plan["status"], "disabled");
        } else if cfg!(windows) && plan["status"] == "ready" {
            assert_eq!(plan["args"], json!(["--list", "--quiet", "--running"]));
        } else {
            assert_eq!(plan["status"], "offline");
        }
    }
    let workspace = env::current_dir().unwrap();
    fs::create_dir_all(".vibe").unwrap();
    save("wsl.hosts_enabled", "false");
    fs::copy("settings/settings.toml", ".vibe/settings.toml").unwrap();
    save("wsl.hosts_enabled", "true");
    let params = json!({"workspace":workspace});
    assert_ne!(
        call(&mut b, "remote.wsl.startup", params.clone())["status"],
        "disabled"
    );
    fs::copy(".vibe/settings.toml", ".vibe/settings.local.toml").unwrap();
    assert_eq!(
        call(&mut b, "remote.wsl.startup", params)["status"],
        "disabled"
    );
}

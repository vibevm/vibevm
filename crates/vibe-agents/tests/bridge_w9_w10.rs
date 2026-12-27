#![deny(unsafe_code)]
use serde_json::{Value, json};
use vibe_agents::{
    bots::Memory, daemon::admission::Limit, runtime::bridge::Bridge, state_api::rpc::Caller,
};
fn open(tmp: &tempfile::TempDir) -> Bridge {
    Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap()
}
fn raw(b: &mut Bridge, m: &str, p: Value, token: &str) -> Value {
    b.dispatch(
        serde_json::from_value(
            json!({"id":"test","method":m,"params":p,"authToken":token,"caller":"owner"}),
        )
        .unwrap(),
    )
}
fn call(b: &mut Bridge, m: &str, p: Value) -> Value {
    let r = raw(b, m, p, "owner");
    assert_eq!(r["ok"], true, "{m} {r}");
    r["result"].clone()
}
const BOT: &str = "+++\nname='helper'\nagent='shell'\n+++\nCollect summaries.";
const RULE: &str =
    "+++\nname='daily'\nagent='shell'\non=['webhook']\nenabled=true\n+++\nReview changes.";
// SET-REMOTE-ACTIVE-RUNTIME-ENVIRONMENT
#[test]
fn active_runtime_migrates_once_and_tracks_host_settings() {
    if std::env::var_os("VIBE_RUNTIME_TEST_CHILD").is_none() {
        let host = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "active_runtime_migrates_once_and_tracks_host_settings",
            ])
            .env("VIBE_SETTINGS", host.path())
            .env("VIBE_RUNTIME_TEST_CHILD", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let path =
        std::path::PathBuf::from(std::env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml");
    let selected = || {
        let root: toml::Table = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        root["agents"]["remote"]["active_runtime_environment"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    std::fs::write(
        tmp.path().join("hosts.json"),
        r#"{"hosts":["build","dev"],"default":"build"}"#,
    )
    .unwrap();
    let mut b = open(&tmp);
    let migrated = || {
        let doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(tmp.path().join("hosts.json")).unwrap()).unwrap();
        assert!(doc.get("default").is_none());
        assert!(!path.with_file_name("active-runtime.migrated").exists());
    };
    migrated();
    assert_eq!(selected(), "build");
    call(&mut b, "remote.hosts.default_set", json!({"host":"dev"}));
    migrated();
    assert_eq!(selected(), "dev");
    drop(b);
    std::fs::write(
        &path,
        "[agents.remote]\nactive_runtime_environment = 'build'\n",
    )
    .unwrap();
    assert_eq!(
        call(&mut open(&tmp), "remote.hosts.list", json!({}))["default"],
        "build"
    );
    std::fs::write(&path, "").unwrap();
    assert_eq!(
        call(&mut open(&tmp), "remote.hosts.list", json!({}))["default"],
        "here"
    );
}

#[test]
fn reopen_catalog_rules_waits_and_mail() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = open(&tmp);
    for m in ["remote.hosts.add", "remote.hosts.default_set"] {
        call(&mut b, m, json!({"host":"build"}));
    }
    assert!(
        call(&mut b, "remote.ssh.plan", json!({"host":"build"}))["args"]
            .as_array()
            .unwrap()
            .contains(&json!("StrictHostKeyChecking=yes"))
    );
    call(
        &mut b,
        "automations.toggle",
        json!({"name":"daily","text":RULE,"trust":true,"enabled":true}),
    );
    call(
        &mut b,
        "automations.waits.add",
        json!({"target":"helper","pr":"my/project#42","once":true}),
    );
    call(&mut b, "bots.create", json!({"text":BOT}));
    call(&mut b, "bots.sleep", json!({"name":"helper"}));
    drop(b);
    let mut b = open(&tmp);
    let h = call(&mut b, "remote.hosts.list", json!({}));
    assert_eq!(h["default"], "build");
    assert_eq!(h["hosts"][0]["health"], "disconnected");
    let ru = call(&mut b, "remote.hosts.list", json!({"en":false}));
    assert_eq!(ru["hosts"][0]["health"], "отключён");
    assert_eq!(
        call(&mut b, "automations.list", json!({}))["rules"][0]["trusted"],
        true
    );
    assert_eq!(
        call(&mut b, "automations.waits.list", json!({}))["waits"][0]["owner"],
        "helper"
    );
    assert_eq!(
        call(&mut b, "automations.run_now", json!({"name":"daily"}))["queued"],
        true
    );
    call(&mut b, "automation.pause", json!({}));
    assert_eq!(
        call(&mut b, "automations.pause_status", json!({}))["paused"],
        true
    );
    assert_eq!(call(&mut b, "automations.tick", json!({}))["paused"], true);
    assert_eq!(
        call(&mut b, "bots.list", json!({}))["bots"][0]["sleeping"],
        true
    );
    call(
        &mut b,
        "bots.send_mail",
        json!({"name":"helper","message":"hello"}),
    );
    let bots = call(&mut b, "bots.list", json!({}));
    assert_eq!(bots["bots"][0]["sleeping"], false);
    assert_eq!(bots["bots"][0]["mail"], 1);
    call(&mut b, "bots.wake", json!({"name":"helper"}));
    call(&mut b, "remote.hosts.remove", json!({"host":"build"}));
    assert_eq!(
        call(&mut b, "remote.hosts.list", json!({}))["default"],
        "here"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (file, mode) in [
            ("bots", 0o700),
            ("automations", 0o700),
            ("automations/daily.md", 0o600),
            ("bots/helper.md", 0o600),
            ("hosts.json", 0o600),
            ("workflows/index.json", 0o600),
        ] {
            assert_eq!(
                tmp.path()
                    .join(file)
                    .metadata()
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                mode
            );
        }
    }
}
#[test]
fn pairing_is_single_use_and_admin_cannot_be_forged() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = open(&tmp);
    for method in [
        "remote.ssh.trust",
        "remote.ssh.forget",
        "remote.pair.create",
        "bots.create",
        "bots.memory.undo",
        "bots.delete",
    ] {
        assert_eq!(
            raw(&mut b, method, json!({"caller":"owner"}), "other")["ok"],
            false
        );
    }
    let offer = call(&mut b, "remote.pair.create", json!({"tty":true}));
    let args = json!({"code":offer["code"],"device":vec![5;32]});
    call(&mut b, "remote.pair.verify", args.clone());
    assert_eq!(
        raw(&mut b, "remote.pair.verify", args, "owner")["ok"],
        false
    );
    for m in ["remote.wsl.list", "remote.vm.status", "remote.relay.status"] {
        call(&mut b, m, json!({}));
    }
    assert_eq!(
        raw(
            &mut b,
            "remote.hosts.add",
            json!({"host":"-oProxyCommand"}),
            "owner"
        )["ok"],
        false
    );
}
#[test]
fn memory_is_separate_from_definition() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = open(&tmp);
    call(&mut b, "bots.create", json!({"text":BOT}));
    let memory = Memory::open(tmp.path(), "helper").unwrap();
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    memory.remember(Caller::Owner, "helper", t, "one").unwrap();
    let p = json!({"name":"helper"});
    call(
        &mut b,
        "bots.memory.forget",
        json!({"name":"helper","line":"- one"}),
    );
    let v = call(&mut b, "bots.memory.list", p.clone());
    let id = v["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_u64().unwrap())
        .max()
        .unwrap();
    call(&mut b, "bots.memory.undo", json!({"name":"helper","id":id}));
    assert_eq!(raw(&mut b, "bots.delete", p, "owner")["ok"], false);
    call(
        &mut b,
        "bots.delete",
        json!({"name":"helper","delete_bot":true}),
    );
    assert_eq!(memory.load(Caller::Owner, "helper", None).unwrap(), "- one");
}

#[test]
fn webhook_uses_host_key_and_rejects_replay() {
    use sha2::{Digest, Sha256};
    let tmp = tempfile::tempdir().unwrap();
    let mut b = open(&tmp);
    let key = [42u8; 64];
    std::fs::write(tmp.path().join("workflows/webhook.key"), key).unwrap();
    let stamp = std::time::UNIX_EPOCH
        .elapsed()
        .unwrap()
        .as_secs()
        .to_string();
    let inner = Sha256::new()
        .chain_update(key.map(|x| x ^ 0x36))
        .chain_update(&stamp)
        .chain_update(b".sample")
        .finalize();
    let sig = Sha256::new()
        .chain_update(key.map(|x| x ^ 0x5c))
        .chain_update(inner)
        .finalize();
    let m = "automations.webhook.verify";
    let mut p = json!({"headers":[["X-Vibe-Timestamp",stamp],["X-Vibe-Signature-256",format!("sha256={sig:x}")]],"body":"changed"});
    assert_eq!(raw(&mut b, m, p.clone(), "owner")["ok"], false);
    p["body"] = json!("sample");
    call(&mut b, m, p.clone());
    assert_eq!(raw(&mut b, m, p, "owner")["ok"], false);
}

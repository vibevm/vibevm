#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command, time::Duration};
use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};
use vibe_secrets::vault::{Cipher, Failure, Vault};
use vibe_wt::forge::{ForgeError, HttpTransport, Reply, preferences::GitPreferences, workspace};

// A fresh process isolates global readers and allows changing clone markers safely.
fn child(name: &str, root: &Path, marker: &str) {
    let settings = vibe_agents::backends::third_party::private_folder().unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(root)
        .env("S10C_CHILD", name)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("VIBE_SETTINGS", settings.path())
        .env("VIBE_CLONE_IDENTITY_MARKER", marker)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_WORKTREE_CREATE_TIMEOUT")
        .env_remove("VIBE_WORKTREE_CREATE_TIMEOUT_MS")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .env_remove("VIBE_OFFLINE")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{out:?}"
    );
}
fn isolated(name: &str, test: impl FnOnce()) {
    if env::var("S10C_CHILD").as_deref() == Ok(name) {
        test();
    } else {
        let tmp = tempfile::tempdir().unwrap();
        child(name, tmp.path(), "original");
    }
}
fn set(layer: &str, key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args([
            "prefs",
            "set",
            &format!("agents.{key}"),
            value,
            "--layer",
            layer,
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}={value}: {out:?}");
}
fn bridge() -> Bridge {
    let dir = env::current_dir().unwrap().join("state");
    Bridge::new_with_state(&dir, "owner", Limit::resolve(None).unwrap()).unwrap()
}
fn rpc(b: &mut Bridge, method: &str, params: Value) -> Value {
    b.dispatch(
        serde_json::from_value(json!({
            "id":"witness", "authToken":"owner", "method":method, "params":params
        }))
        .unwrap(),
    )
}
fn call(b: &mut Bridge, method: &str, params: Value) -> Value {
    let mut reply = rpc(b, method, params);
    assert_eq!(reply["ok"], true, "{method}: {reply}");
    reply["result"].take()
}
fn offer(b: &mut Bridge) -> Value {
    call(b, "remote.pair.create", json!({"tty":true}))["reach"].take()
}

// SET-MOBILE-PAIRING-ROUTE-POLICY
#[test]
fn pairing_route_policy() {
    isolated("pairing_route_policy", || {
        let mut b = bridge();
        set("L1", "mobile.pairing_advertise_lan_with_relay", "false");
        for (policy, kind) in [("automatic", "relay"), ("local-only", "lan")] {
            set("L1", "mobile.pairing_route_policy", policy);
            let plan = offer(&mut b);
            assert_eq!(plan["relay_enabled"], kind == "relay");
            assert_eq!(plan["routes"], json!([{"kind":kind}]));
        }
    });
}

// SET-REMOTE-PAIRING-INTERFACE
#[test]
fn pairing_interface() {
    isolated("pairing_interface", || {
        let mut b = bridge();
        set("L1", "mobile.pairing_route_policy", "local-only");
        set(
            "L1",
            "remote.serve_port_and_bind",
            r#"{bind="0.0.0.0",port=8001}"#,
        );
        for (adapter, ip) in [("eth0", "192.0.2.1"), ("eth1", "192.0.2.2")] {
            set(
                "L1",
                "remote.pairing_interface",
                &format!(r#"{{adapter="{adapter}",ip="{ip}"}}"#),
            );
            let route = &offer(&mut b)["routes"][0];
            assert_eq!(route["adapter"], adapter);
            assert_eq!(route["host"], ip);
            assert_eq!(route["port"], 8001);
        }
    });
}

// SET-REMOTE-SERVE-PORT-AND-BIND
#[test]
fn pairing_bind() {
    isolated("pairing_bind", || {
        let mut b = bridge();
        set("L1", "mobile.pairing_route_policy", "local-only");
        let key = "remote.serve_port_and_bind";
        for (field, host, port) in [("host", "lan.example", 1), ("bind", "::1", 65535)] {
            set("L1", key, &format!(r#"{{{field}="{host}",port={port}}}"#));
            let route = &offer(&mut b)["routes"][0];
            assert_eq!(route["bind"], host);
            assert_eq!(route["host"], host);
            assert_eq!(route["port"], port);
        }
        for bad in [
            r#"{bind="localhost",port=0}"#,
            r#"{bind="localhost",port=65536}"#,
            r#"{bind="bad host",port=80}"#,
            r#"{bind="999.1.1.1",port=80}"#,
        ] {
            set("L1", key, bad);
            assert_eq!(
                rpc(&mut b, "remote.pair.create", json!({"tty":true}))["error"]["code"],
                "pair_denied",
                "{bad}"
            );
        }
    });
}

// SET-MOBILE-PAIRING-ADVERTISE-LAN-WITH-RELAY
#[test]
fn advertise_lan() {
    isolated("advertise_lan", || {
        let mut b = bridge();
        set("L1", "mobile.pairing_route_policy", "automatic");
        set(
            "L1",
            "remote.pairing_interface",
            r#"{adapter="lan",ip="192.0.2.7"}"#,
        );
        for enabled in [true, false] {
            set(
                "L1",
                "mobile.pairing_advertise_lan_with_relay",
                &enabled.to_string(),
            );
            let plan = offer(&mut b);
            assert_eq!(plan["lan_advertised"], enabled);
            let mut routes = vec![json!({"kind":"relay"})];
            if enabled {
                routes.push(json!({"kind":"lan","adapter":"lan","host":"192.0.2.7"}));
            }
            assert_eq!(plan["routes"], json!(routes));
        }
    });
}

struct Unavailable;
impl Cipher for Unavailable {
    fn seal_base64(&self, _: &[u8; 32], _: &str, _: &[u8]) -> Result<String, Failure> {
        Err(Failure::Unavailable)
    }
    fn open_base64(&self, _: &[u8; 32], _: &str, _: &str) -> Result<Vec<u8>, Failure> {
        Err(Failure::Unavailable)
    }
}
// SET-REMOTE-PLAINTEXT-CREDENTIAL-FALLBACK
#[test]
fn vault_fallback() {
    isolated("vault_fallback", || {
        let root = std::path::PathBuf::from(env::var_os("VIBE_SETTINGS").unwrap());
        // OptionalChoice has one affirmative value. Disable via the preferences editor's clear action.
        set("L1", "remote.plaintext_credential_fallback", "plaintext");
        let vault = || Vault::new(&root, None, &Unavailable);
        vault().put("example", b"sample").unwrap();
        assert_eq!(vault().get("example").unwrap().unwrap(), b"sample");
        vibe_settings::agents::Writer::InteractiveTui
            .clear(
                &root.join("settings.toml"),
                vibe_settings::loader::Layer::L1,
                "agents.remote.plaintext_credential_fallback",
            )
            .unwrap();
        assert_eq!(vault().put("other", b"sample"), Err(Failure::Unavailable));
        assert_eq!(vault().get("example"), Err(Failure::Denied));
    });
}

// SET-GIT-WORKTREE-CREATE-TIMEOUT
#[test]
fn create_timeout() {
    isolated("create_timeout", || {
        for ms in [240000u64, 480000] {
            set("L1", "git.worktree_create_timeout", &ms.to_string());
            let prefs = GitPreferences::host(&vibe_wt::WtEnv::from_process()).unwrap();
            let plan = prefs
                .create(
                    &env::current_dir().unwrap().join("checkout"),
                    "",
                    "feature",
                    "HEAD",
                    cfg!(windows),
                )
                .unwrap();
            let execute = |args: &[String], deadline| {
                assert!(args.iter().any(|a| a == "add"));
                Ok(deadline)
            };
            assert_eq!(
                plan.dispatch(execute, execute, |_| {}).unwrap(),
                Duration::from_millis(ms)
            );
        }
    });
}

// Only the network is simulated: workspace refresh resolves the checkout and classifies reviewers.
struct PullRequest;
impl HttpTransport for PullRequest {
    fn get(
        &self,
        url: &reqwest::Url,
        _: &str,
        _: Option<&vibe_wt::env::SecretToken>,
    ) -> Result<Reply, ForgeError> {
        let pr = json!({"number":1,"title":"Review","state":"open","base":{"ref":"main"},
            "head":{"ref":"topic","repo":{"full_name":"team/demo"},"sha":"a".repeat(40)},
            "requested_reviewers":[{"login":"Helper","type":"User"}]});
        let body = match url.path().rsplit('/').next().unwrap() {
            "pulls" => json!([pr]),
            "1" => pr,
            "check-runs" => json!({"total_count":0,"check_runs":[]}),
            "status" => json!({"total_count":0,"statuses":[]}),
            path => panic!("unexpected request {path}"),
        };
        Ok(Reply {
            status: 200,
            location: None,
            body: serde_json::to_vec(&body).unwrap(),
        })
    }
}
// SET-GIT-PR-BOT-AUTHOR-OVERRIDES
#[test]
fn bot_authors() {
    isolated("bot_authors", || {
        for args in [
            &["init", "-b", "topic"][..],
            &[
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.org",
                "commit",
                "--allow-empty",
                "-m",
                "initial",
            ],
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/team/demo.git",
            ],
        ] {
            let out = Command::new("git").args(args).output().unwrap();
            assert!(out.status.success(), "{out:?}");
        }
        for layer in ["L1", "L3"] {
            for (list, expected) in [
                (r#"["helper"]"#, ""),
                (r#"["other"]"#, "Review requested: Helper"),
            ] {
                set(layer, "git.pr_bot_author_overrides", list);
                let mut live = None;
                workspace::refresh(
                    &env::current_dir().unwrap(),
                    false,
                    &PullRequest,
                    |snapshot| {
                        if let Some(s) = snapshot
                            && s.cached_age.is_none()
                        {
                            live = Some(s.review.excerpt);
                        }
                    },
                )
                .unwrap();
                assert_eq!(live.as_deref(), Some(expected), "{layer}: {list}");
            }
        }
    });
}

// SET-ACCOUNTS-MANAGED-DISPLAY-NAMES
#[test]
fn display_names() {
    isolated("display_names", || {
        use vibe_agents::accounts::rotation::{Account, Registry};
        let entry = Account {
            id: "work".into(),
            label: "initial".into(),
            runtime: "local".into(),
            paused: false,
            subscription: true,
            authenticated_ms: 1,
            signed_out_ms: None,
            cooldown_ms: 0,
            windows: vec![],
        };
        let reg = Registry::new("codex", vec![entry], "work").unwrap();
        fs::create_dir("state").unwrap();
        fs::write(
            "state/accounts.json",
            serde_json::to_vec(&json!([1,{"pools":{"codex":reg},"homes":{}}])).unwrap(),
        )
        .unwrap();
        for name in ["Office", "Personal"] {
            set(
                "L1",
                "accounts.managed_display_names",
                &format!(r#"{{"codex/work"="{name}"}}"#),
            );
            let view = call(&mut bridge(), "accounts.list", json!({"provider":"codex"}));
            assert_eq!(view["accounts"][0]["label"], name);
        }
    });
}

// SET-CLI-CLONE-IDENTITY-MARKER
#[test]
fn clone_identity() {
    use vibe_agents::remote::{hosts::Installation, pairing::Devices};
    if env::var("S10C_CHILD").as_deref() == Ok("clone_identity") {
        let mut b = bridge();
        if env::var("VIBE_CLONE_IDENTITY_MARKER").unwrap() == "original" {
            call(&mut b, "remote.hosts.add", json!({"host":"box.example"}));
        }
        Devices::local(&env::current_dir().unwrap().join("state")).unwrap();
        let view = call(&mut b, "remote.hosts.list", json!({}));
        assert_eq!(view["hosts"][0]["host"], "box.example");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let open = |marker| {
        child("clone_identity", tmp.path(), marker);
        // Opening in the parent could apply a marker inherited from the developer's shell.
        let saved = fs::read(tmp.path().join("state/installation.json")).unwrap();
        serde_json::from_slice::<Installation>(&saved).unwrap().id
    };
    let original = open("original");
    let clone = open("clone");
    assert_ne!(original, clone);
    assert_eq!(clone, open("clone"));
}

// SET-REMOTE-ACTIVE-RUNTIME-ENVIRONMENT
#[test]
fn active_runtime() {
    isolated("active_runtime", || {
        let mut b = bridge();
        let hosts = ["first.example", "second.example"];
        for host in hosts {
            call(&mut b, "remote.hosts.add", json!({"host":host}));
        }
        for host in hosts {
            set("L1", "remote.active_runtime_environment", host);
            assert_eq!(
                call(&mut b, "remote.hosts.list", json!({}))["default"],
                host
            );
        }
        call(&mut b, "remote.hosts.default_set", json!({"host":hosts[0]}));
        assert_eq!(
            call(&mut b, "remote.hosts.list", json!({}))["default"],
            hosts[0]
        );
    });
}

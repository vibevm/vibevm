#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output, Stdio},
};
use vibe_agents::*;

struct Rig(tempfile::TempDir);
impl Rig {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .env_clear()
            .env("HOME", self.0.path())
            .env("USERPROFILE", self.0.path())
            .env("VIBE_SETTINGS", self.0.path().join(".vibe"))
            .env("VIBE_AGENTS_STATE_DIR", self.0.path().join("state"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .current_dir(self.0.path())
            .stdin(Stdio::null())
            .arg("agents")
            .args(args)
            .arg("--json")
            .output()
            .unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

#[test]
fn all_hook_mutations_require_exact_consent() {
    let r = Rig::new();
    let path = r.0.path().join(".claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"{"private":"unrelated-secret"}"#).unwrap();
    for action in ["install", "refresh", "remove"] {
        let before = fs::read(&path).unwrap();
        let backup = path.with_extension("json.bak");
        let backup_before = fs::read(&backup).ok();
        let plan = r.json(&["hooks", action, "--agents", "claude", "--dry-run"]);
        assert!(!plan.to_string().contains("unrelated-secret"));
        let hash = plan["plan_hash"].as_str().unwrap();
        assert!(hash.starts_with("sha256:") && hash.len() == 71);
        assert!(plan["apply_hint"].as_str().unwrap().contains(hash));
        for extra in [vec![], vec!["--apply", "sha256:wrong"]] {
            let mut args = vec!["hooks", action, "--agents", "claude"];
            args.extend(extra);
            let out = r.run(&args);
            assert_eq!(out.status.code(), Some(8), "{out:?}");
            let refusal: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(refusal["plan_hash"], hash);
            assert_eq!(refusal["apply_hint"], plan["apply_hint"]);
        }
        for flag in ["--yes", "--auto", "--assume-yes"] {
            assert!(
                !r.run(&["hooks", action, "--agents", "claude", flag])
                    .status
                    .success()
            );
        }
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read(&backup).ok(), backup_before);
        // Change even an unrelated field after review: the old approval is stale.
        let mut changed: Value = serde_json::from_slice(&before).unwrap();
        changed["foreign"] = json!(action);
        let changed = changed.to_string();
        fs::write(&path, &changed).unwrap();
        assert_eq!(
            r.run(&["hooks", action, "--agents", "claude", "--apply", hash])
                .status
                .code(),
            Some(8)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), changed);
        let plan = r.json(&["hooks", action, "--agents", "claude", "--dry-run"]);
        r.json(&[
            "hooks",
            action,
            "--agents",
            "claude",
            "--apply",
            plan["plan_hash"].as_str().unwrap(),
        ]);
    }
    assert!(!fs::read_to_string(path).unwrap().contains("hook-emit"));
}

#[test]
fn host_failure_envelope_survives_json() {
    use vibe_agents::state_api::transport::{Framing, Listener};
    for args in [
        vec!["attach", "missing"],
        vec!["daemon", "--stop"],
        vec!["daemon", "--status"],
    ] {
        let r = Rig::new();
        let root = r.0.path().join("state/runtime");
        vibe_mux::private(&root).unwrap();
        #[allow(unused_mut)]
        let mut listener = Listener::bind(&root, "test").unwrap();
        fs::write(
            root.join("runtime.json"),
            json!({"endpoint":listener.endpoint,"token":"test-token"}).to_string(),
        )
        .unwrap();
        let host = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            let request = Framing::Length
                .receive(std::io::BufReader::new(&mut stream))
                .unwrap();
            let response = json!({"id":request["id"],"ok":false,
                "error":{"code":"pty_missing","message":"Host-specific explanation",
                    "details":{"terminal":"missing","retry":false},"hint":"Choose a live terminal"},
                "extra":{"host":"local"}});
            Framing::Length.send(&mut stream, &response).unwrap();
            response
        });
        let out = r.run(&args);
        assert!(!out.status.success(), "{out:?}");
        let actual: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(actual, host.join().unwrap());
    }
}

#[test]
fn status_cli_keeps_plain_and_background_labels() {
    let r = Rig::new();
    let owner = PaneOwner {
        id: "lead".into(),
        workspace: WorkspaceRef {
            host: "local".into(),
            worktree_id: "work".into(),
        },
        provider: Some(Tier1Agent::Claude),
        pid: Some(42),
        session_id: Some("root".into()),
        launch_token: "test-token".into(),
        structured: true,
        local: true,
    };
    let mut service = AgentsService::held(r.0.path().join("state"), [owner]).unwrap();
    service.open().unwrap();
    for background in [false, true] {
        service
            .update(|engine, now| {
                let mut lead = LeadStatus::new(BaseState::Working);
                if background {
                    lead.details.background_commands.push("build".into());
                }
                assert!(engine.ingest_hook(
                    HookInputEvent {
                        id: "lead".into(),
                        provider: Tier1Agent::Claude,
                        pid: Some(42),
                        launch_token: "test-token".into(),
                        session_id: Some("root".into()),
                        continues: None,
                        turn_id: Some("turn".into()),
                        edge: HookEdge::Update,
                        lead
                    },
                    now
                ));
            })
            .unwrap();
        let value = r.json(&["status"]);
        assert_eq!(
            value["rows"][0]["label"]["en"],
            if background {
                "working · in background"
            } else {
                "working"
            }
        );
        assert_eq!(
            value["rows"][0]["label"]["ru"],
            if background {
                "работает · в фоне"
            } else {
                "работает"
            }
        );
    }
}

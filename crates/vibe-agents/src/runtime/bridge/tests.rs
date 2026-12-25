#![deny(unsafe_code)]
use super::*;

#[test]
fn authorization_and_stale_stop() {
    let mut b = Bridge::new("owner", Limit::resolve(None).unwrap()).unwrap();
    b.rpc.tokens.launched("child").unwrap();
    let call = |method: &str, token: &str, params: Value| {
        serde_json::from_value(
            json!({"id":"a","method":method,"authToken":token,"params":params,"caller":"owner"}),
        )
        .unwrap()
    };
    assert_eq!(
        b.handle(&call("pairing.admin", "child", json!({}))),
        Err("forbidden")
    );
    assert_eq!(
        b.handle(&call("service.shutdown", "unknown", json!({}))),
        Err("unauthorized")
    );
    assert!(!b.stopping);
    assert_eq!(
        b.handle(&call(
            "pty.terminate",
            "owner",
            json!({"ids":["gone","gone2"],"confirmed":true})
        ))
        .unwrap()["notice"],
        "2 агента уже завершились"
    );
}

#[test]
fn launched_agent_is_confined_to_its_live_pane() {
    use std::sync::{Arc, Mutex};
    struct Test(Arc<Mutex<crate::term::Terminal>>);
    impl Session for Test {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!()
        }
        fn resize(&mut self, _: u16, _: u16) -> io::Result<()> {
            panic!()
        }
        fn exited(&mut self) -> io::Result<bool> {
            Ok(false)
        }
        fn screen(&self) -> Arc<Mutex<crate::term::Terminal>> {
            self.0.clone()
        }
    }
    let mut b = Bridge::new("owner", Limit::resolve(None).unwrap()).unwrap();
    b.launch_session = |_, _, _, _, _| {
        Ok(Box::new(Test(Arc::new(Mutex::new(
            crate::term::Terminal::new(10, 2, 10),
        )))))
    };
    let open = json!({"provider":"codex","cwd":std::env::current_dir().unwrap()});
    let own = b.launch(&open).unwrap()["id"].clone();
    let other = b.launch(&open).unwrap()["id"].clone();
    let token = b.live[own.as_str().unwrap()].token.clone();
    let request = |method: &str, id: &Value| {
        serde_json::from_value(json!({
            "id":"test", "method":method, "authToken":token, "caller":"owner",
            "params":{"id":id,"ids":[other],"confirmed":true,"text":"test","human":true,"cols":10,"rows":2}
        }))
        .unwrap()
    };
    for method in [
        "service.shutdown",
        "service.handover",
        "automation.resume",
        "pty.terminate",
        "vibe.limit.set",
        "power.reconcile",
        "pty.paste",
        "pty.restart",
        "terminal.park",
        "pty.wake",
        "pty.ack",
        "pty.image",
        "pairing.admin",
        "pty.open",
        "pty.roster",
        "service.health",
        "pty.osc52.poll",
        "pty.osc52.decide",
        "delivery.send",
        "delivery.observe",
        "delivery.queue.list",
        "delivery.queue.edit",
        "delivery.queue.remove",
        "delivery.queue.reorder",
        "artifacts.grant",
        "artifacts.read",
        "artifacts.write",
        "karman.list",
        "karman.push",
        "karman.pin",
        "karman.delete",
        "presets.list",
        "presets.upsert",
        "presets.delete",
    ] {
        assert_eq!(
            b.handle(&request(method, &own)),
            Err("forbidden"),
            "{method}"
        );
    }
    for method in [
        "pty.terminate",
        "pty.send",
        "pty.snapshot",
        "vibe.pty.bind",
        "vibe.pty.label",
        "pty.geometry",
        "pty.detach",
        "pty.search",
        "pty.links",
        "pty.send_exit_chord",
    ] {
        assert_eq!(
            b.handle(&request(method, &other)),
            Err("forbidden"),
            "{method}"
        );
    }
    assert!(b.handle(&request("pty.snapshot", &own)).is_ok());
    assert!(!b.stopping && !b.declined);
    for id in [&own, &other] {
        assert!(b.host.session(id.as_str().unwrap()).is_some());
    }
}

#[test]
fn tracked_exit_codes_reconcile_in_status_engine() {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };
    struct Probe {
        term: Arc<Mutex<crate::term::Terminal>>,
        done: Arc<AtomicBool>,
        code: Option<i32>,
    }
    impl Session for Probe {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }
        fn resize(&mut self, _: u16, _: u16) -> io::Result<()> {
            Ok(())
        }
        fn exited(&mut self) -> io::Result<bool> {
            Ok(self.done.load(Ordering::Acquire))
        }
        fn screen(&self) -> Arc<Mutex<crate::term::Terminal>> {
            self.term.clone()
        }
    }
    impl signals::ExitProbe for Probe {
        fn harvest_exit_code(&mut self) -> Option<i32> {
            self.code
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    for (pane_id, token, exit_code, expected_attention) in [
        (
            "local:clean",
            "tok-clean",
            Some(0),
            crate::AttentionState::Exited,
        ),
        (
            "local:crash",
            "tok-crash",
            Some(23),
            crate::AttentionState::Failed,
        ),
    ] {
        let done = Arc::new(AtomicBool::new(false));
        let done_handle = done.clone();
        let sig = signals::Signals::default();
        let exit_slot = sig.exit.clone();
        b.service
            .as_ref()
            .unwrap()
            .update(|engine, now| {
                engine.register(
                    crate::PaneOwner {
                        id: pane_id.into(),
                        workspace: crate::WorkspaceRef {
                            host: "local".into(),
                            worktree_id: tmp.path().display().to_string(),
                        },
                        provider: Some(crate::Tier1Agent::Claude),
                        pid: None,
                        session_id: None,
                        launch_token: token.into(),
                        structured: false,
                        local: true,
                    },
                    now,
                )
            })
            .unwrap();
        b.rpc.tokens.launched(token).unwrap();
        b.host
            .attach_or_spawn(pane_id, Intent::Interactive, true, || {
                Ok(Box::new(signals::Tracked(
                    Probe {
                        term: Arc::new(Mutex::new(crate::term::Terminal::new(80, 24, 100))),
                        done: done_handle,
                        code: exit_code,
                    },
                    exit_slot.clone(),
                )))
            })
            .unwrap();
        b.live.insert(
            pane_id.into(),
            Entry {
                mail: Default::default(),
                signals: sig,
                line_count: 0,
                row: json!({"id":pane_id,"provider":"claude","name":"claude","cwd":tmp.path(),"kind":"agent"}),
                token: token.into(),
                size: Ownership::default(),
                announced: true,
                automated: false,
                pastes: Default::default(),
            },
        );
        done.store(true, Ordering::Release);
        b.reap();
        assert_eq!(exit_slot.get().copied(), Some(exit_code));
        let rec = b
            .service
            .as_ref()
            .unwrap()
            .update(|engine, _| engine.get(&pane_id.into()).cloned())
            .unwrap()
            .unwrap();
        assert!(rec.ended);
        assert_eq!(rec.attention_state, expected_attention);
    }
}

#[test]
fn planned_launch_pty_roundtrips_env_hooks_and_exit_code() {
    let tmp = tempfile::tempdir().unwrap();
    let b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    let ep = b.service.as_ref().unwrap().endpoint().unwrap().clone();
    let pane_id = "local:planned-pane";
    let launch_tok = "planned-tok-77";
    b.service
        .as_ref()
        .unwrap()
        .update(|engine, now| {
            engine.register(
                crate::PaneOwner {
                    id: pane_id.into(),
                    workspace: crate::WorkspaceRef {
                        host: "local".into(),
                        worktree_id: tmp.path().display().to_string(),
                    },
                    provider: Some(crate::Tier1Agent::Claude),
                    pid: None,
                    session_id: None,
                    launch_token: launch_tok.into(),
                    structured: false,
                    local: true,
                },
                now,
            )
        })
        .unwrap();
    let overlay =
        crate::hooks::installer::launch_hook_overlay(crate::Tier1Agent::Claude, &ep, launch_tok);
    let env_dump = tmp.path().join("child-env.txt");
    #[cfg(unix)]
    let args = vec![
        "-c".into(),
        format!("env > '{}' && exit 42", env_dump.display()),
    ];
    #[cfg(windows)]
    let args = vec![
        "/d".into(),
        "/c".into(),
        format!("set VIBE_ > \"{}\" & exit /b 42", env_dump.display()),
    ];
    let exit_slot: signals::Exit = Default::default();
    let mut session = launch_planned_agent(
        "shell",
        tmp.path(),
        launch_tok,
        args,
        PaneContext {
            service: "svc-main",
            pane: pane_id,
        },
        overlay.env,
        exit_slot.clone(),
    )
    .unwrap();
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while !session.exited().unwrap() {
        assert!(Instant::now() < deadline, "planned PTY child timed out");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(exit_slot.get().copied(), Some(Some(42)));
    let raw = std::fs::read_to_string(&env_dump).unwrap();
    let child_env: BTreeMap<String, String> = raw
        .lines()
        .filter_map(|l| l.trim_end_matches('\r').split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    assert_eq!(child_env["VIBE_AGENT_LAUNCH_TOKEN"], launch_tok);
    assert_eq!(child_env["VIBE_AGENT_LAUNCH"], launch_tok);
    assert_eq!(child_env["VIBE_LAUNCH_TOKEN"], launch_tok);
    assert_eq!(child_env["VIBE_PANE_KEY"], pane_id);
    assert_eq!(child_env["VIBE_AGENT_PANE"], pane_id);
    assert_eq!(child_env["VIBE_AGENT_HOOK_PORT"], ep.port.to_string());
    assert_eq!(child_env["VIBE_AGENT_HOOK_TOKEN"], ep.token);
    assert_eq!(child_env["VIBE_MUX_PANE"], pane_id);
    assert_eq!(child_env["VIBE_MUX_PARENT_ID"], "svc-main");

    let mut out = Vec::new();
    let rc = crate::hooks::win_hook::run_hook_emit(
        io::Cursor::new(r#"{"hook_event_name":"UserPromptSubmit","prompt":"ping"}"#),
        &mut out,
        &child_env,
    );
    assert_eq!(rc, 0);
    let (snap, _) = b.service.as_ref().unwrap().snapshot().unwrap();
    let rec = snap.rows.iter().find(|r| r.owner.id.0 == pane_id).unwrap();
    assert_eq!(rec.attention_state, crate::AttentionState::Working);
}

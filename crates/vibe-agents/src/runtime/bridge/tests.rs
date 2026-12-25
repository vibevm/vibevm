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
    let call = |b: &mut Bridge, method, params| b.handle(&owner_req(method, params)).unwrap();
    let pause = call(&mut b, "automation.pause", json!({}));
    assert_eq!(pause["paused"], "manual");
    let auto = json!({"provider":"codex","cwd":open["cwd"],"automated":true});
    for _ in 0..3 {
        assert_eq!(call(&mut b, "pty.open", auto.clone())["skipped"], true);
    }
    assert!(b.live.is_empty());
    let own = call(&mut b, "pty.open", open.clone())["id"].clone();
    assert_eq!(call(&mut b, "service.health", json!({}))["pending"], 3);
    assert_eq!(b.live.len(), 1);
    assert_eq!(call(&mut b, "automation.resume", json!({}))["pending"], 0);
    assert_eq!(call(&mut b, "service.health", json!({}))["pending"], 0);
    assert_eq!(b.live.len(), 1);
    let other = b.launch(&auto).unwrap()["id"].clone();
    b.update_power();
    assert_eq!(b.awake.handle_count(), 1);
    let token = b.live[own.as_str().unwrap()].token.clone();
    let request = |method: &str, id: &Value| {
        serde_json::from_value(json!({
            "id":"test", "method":method, "authToken":token, "caller":"owner",
            "params":{"id":id,"ids":[other],"confirmed":true,"text":"test","human":true,"cols":10,"rows":2}
        }))
        .unwrap()
    };
    for method in
        "service.shutdown service.handover automation.pause automation.resume pty.terminate \
        vibe.limit.set power.reconcile pty.paste pty.restart terminal.park pty.wake pty.ack \
        pty.image pairing.admin pty.open pty.roster service.health pty.osc52.poll \
        pty.osc52.decide delivery.send delivery.observe delivery.queue.list \
        delivery.queue.edit delivery.queue.remove delivery.queue.reorder artifacts.grant \
        artifacts.read artifacts.write karman.list karman.push karman.pin karman.delete \
        presets.list presets.upsert presets.delete"
            .split_whitespace()
    {
        assert_eq!(
            b.handle(&request(method, &own)),
            Err("forbidden"),
            "{method}"
        );
    }
    for method in "pty.terminate pty.send pty.snapshot vibe.pty.bind vibe.pty.label \
        pty.geometry pty.detach pty.search pty.links pty.send_exit_chord"
        .split_whitespace()
    {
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
struct MockPty {
    term: std::sync::Arc<std::sync::Mutex<crate::term::Terminal>>,
    writes: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    code: Option<i32>,
}
impl Session for MockPty {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.writes.lock().unwrap().push(data.to_vec());
        if let Some(body) = data
            .strip_prefix(b"\x1b[200~")
            .and_then(|s| s.strip_suffix(b"\x1b[201~"))
        {
            let mut t = self.term.lock().unwrap();
            t.feed(b"\r\x1b[2K> ");
            t.feed(body);
        } else if data == b"\r" {
            self.term.lock().unwrap().feed(b"\r\n> ");
        }
        Ok(data.len())
    }
    fn resize(&mut self, _: u16, _: u16) -> io::Result<()> {
        Ok(())
    }
    fn exited(&mut self) -> io::Result<bool> {
        Ok(self.done.load(std::sync::atomic::Ordering::Acquire))
    }
    fn screen(&self) -> std::sync::Arc<std::sync::Mutex<crate::term::Terminal>> {
        self.term.clone()
    }
}
impl signals::ExitProbe for MockPty {
    fn harvest_exit_code(&mut self) -> Option<i32> {
        self.code
    }
}
fn owner_req(method: &str, params: Value) -> Request {
    serde_json::from_value(
        json!({"id":"req","method":method,"authToken":"owner","caller":"owner","params":params}),
    )
    .unwrap()
}
fn attach_mock_agent(
    b: &mut Bridge,
    cwd: &Path,
    pane_id: &str,
    token: &str,
    structured: bool,
    code: Option<i32>,
) -> (
    std::sync::Arc<std::sync::Mutex<crate::term::Terminal>>,
    std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    signals::Exit,
) {
    let term = std::sync::Arc::new(std::sync::Mutex::new(crate::term::Terminal::new(
        80, 24, 100,
    )));
    term.lock().unwrap().feed(b"> ");
    let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sig = signals::Signals::default();
    let exit_slot = sig.exit.clone();
    if let Some(service) = &b.service {
        service
            .update(|e, now| {
                e.register(
                    crate::PaneOwner {
                        id: pane_id.into(),
                        workspace: crate::WorkspaceRef {
                            host: "local".into(),
                            worktree_id: cwd.display().to_string(),
                        },
                        provider: Some(crate::Tier1Agent::Claude),
                        pid: None,
                        session_id: None,
                        launch_token: token.into(),
                        structured,
                        local: true,
                    },
                    now,
                )
            })
            .unwrap();
    }
    b.rpc.tokens.launched(token).unwrap();
    let (t2, w2, d2, ex2) = (
        term.clone(),
        writes.clone(),
        done.clone(),
        exit_slot.clone(),
    );
    b.host
        .attach_or_spawn(pane_id, Intent::Interactive, true, move || {
            Ok(Box::new(signals::Tracked(
                MockPty {
                    term: t2,
                    writes: w2,
                    done: d2,
                    code,
                },
                ex2,
            )))
        })
        .unwrap();
    b.live.insert(
        pane_id.into(),
        Entry {
            mail: Default::default(),
            signals: sig,
            line_count: 0,
            row: json!({"id":pane_id,"provider":"claude","name":"auth-retry","cwd":cwd,"structured":structured,"kind":"agent"}),
            token: token.into(),
            size: Ownership::default(),
            announced: true,
            automated: false,
            pastes: Default::default(),
        },
    );
    (term, writes, done, exit_slot)
}
#[test]
fn tracked_exit_codes_reconcile_in_status_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    for (pane_id, token, exit_code, expected) in [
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
        let (_, _, done, exit_slot) =
            attach_mock_agent(&mut b, tmp.path(), pane_id, token, false, exit_code);
        done.store(true, std::sync::atomic::Ordering::Release);
        b.reap();
        assert_eq!(exit_slot.get().copied(), Some(exit_code));
        let rec = b
            .service
            .as_ref()
            .unwrap()
            .update(|engine, _| engine.get(&pane_id.into()).cloned())
            .unwrap()
            .unwrap();
        assert!(rec.ended && rec.attention_state == expected);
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
    let args = {
        let script = tmp.path().join("dump_env.cmd");
        std::fs::write(
            &script,
            "@echo off\r\nset VIBE_ > \"%~1\"\r\nexit /b 42\r\n",
        )
        .unwrap();
        vec![
            "/d".into(),
            "/c".into(),
            script.display().to_string(),
            env_dump.display().to_string(),
        ]
    };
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
#[test]
fn asking_hold_writes_zero_bytes_and_auto_releases_on_idle_or_done() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    let pane_id = "local:ask-pane";
    let token = "ask-tok";
    let (_term, writes, _, _) = attach_mock_agent(&mut b, tmp.path(), pane_id, token, true, None);
    let ep = b.service.as_ref().unwrap().endpoint().unwrap().clone();
    let mut hook_env =
        crate::hooks::installer::launch_hook_overlay(crate::Tier1Agent::Claude, &ep, token).env;
    hook_env.insert("VIBE_PANE_KEY".into(), pane_id.into());
    let emit = |payload: Value| {
        let mut out = Vec::new();
        assert_eq!(
            crate::hooks::win_hook::run_hook_emit(
                io::Cursor::new(payload.to_string()),
                &mut out,
                &hook_env,
            ),
            0
        );
    };
    emit(json!({"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"start"}));
    emit(json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash"}));
    let (snap, _) = b.service.as_ref().unwrap().snapshot().unwrap();
    assert_eq!(snap.rows[0].attention_state, crate::AttentionState::Asking);
    let held = b
        .handle(&owner_req(
            "delivery.send",
            json!({"id":pane_id,"text":"follow up","submit":true,"settleMs":50}),
        ))
        .unwrap();
    assert_eq!(held["receipt"]["held"], "asking");
    assert_eq!(held["receipt"]["inputAccepted"], false);
    assert_eq!(held["queue"].as_array().unwrap().len(), 1);
    assert!(
        writes.lock().unwrap().is_empty(),
        "0 PTY bytes must be written during Asking"
    );
    emit(json!({"hook_event_name":"Stop","session_id":"s1","last_assistant_message":"done"}));
    let after = b
        .handle(&owner_req("delivery.queue.list", json!({"id":pane_id})))
        .unwrap();
    assert!(
        after["queue"].as_array().unwrap().is_empty(),
        "held message must auto-release on Done/Idle"
    );
    assert_eq!(after["receipt"]["inputAccepted"], true);
    let wire = writes.lock().unwrap().concat();
    assert!(wire.starts_with(b"\x1b[200~follow up\x1b[201~\r"));
}
#[test]
fn structured_without_transport_respects_stop_and_writes_only_plain_paste() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    let pane_id = "local:stop-pane";
    let (term, writes, _, _) =
        attach_mock_agent(&mut b, tmp.path(), pane_id, "stop-tok", true, None);
    b.handle(&owner_req(
        "pty.send",
        json!({"id":pane_id,"client":"tui","cols":80,"rows":24,"text":"\u{3}"}),
    ))
    .unwrap();
    assert_eq!(writes.lock().unwrap().as_slice(), [b"\x03".to_vec()]);
    let held = b
        .handle(&owner_req(
            "delivery.send",
            json!({"id":pane_id,"text":"queued after interrupt","state":"idle","submit":false}),
        ))
        .unwrap();
    assert_eq!(held["receipt"]["held"], "interrupted");
    assert_eq!(held["queue"].as_array().unwrap().len(), 1);
    assert_eq!(writes.lock().unwrap().len(), 1);

    term.lock().unwrap().feed(b"\x1b]133;A\x07");
    let released = b
        .handle(&owner_req(
            "delivery.observe",
            json!({"id":pane_id,"state":"idle"}),
        ))
        .unwrap();
    assert!(released["queue"].as_array().unwrap().is_empty());
    assert_eq!(
        writes.lock().unwrap()[1],
        b"\x1b[200~queued after interrupt\x1b[201~"
    );

    b.handle(&owner_req(
        "pty.send",
        json!({"id":pane_id,"client":"tui","cols":80,"rows":24,"text":"\x1b[19~"}),
    ))
    .unwrap();
    let f8_held = b
        .handle(&owner_req(
            "delivery.send",
            json!({"id":pane_id,"text":"queued after f8","state":"idle","submit":false}),
        ))
        .unwrap();
    assert_eq!(f8_held["receipt"]["held"], "interrupted");

    assert_eq!(writes.lock().unwrap().len(), 3);
    let structured_calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = structured_calls.clone();
    b.set_structured_transport(move |id, req| {
        sink.lock().unwrap().push((id.to_owned(), req.text.clone()));
        Ok(())
    });
    let (_st_term, st_writes, _, _) = attach_mock_agent(
        &mut b,
        tmp.path(),
        "local:struct-pane",
        "st-tok",
        true,
        None,
    );
    let ok = b
        .handle(&owner_req(
            "delivery.send",
            json!({"id":"local:struct-pane","text":"structured msg","state":"idle","submit":true}),
        ))
        .unwrap();
    assert_eq!(ok["receipt"]["inputAccepted"], true);
    assert!(st_writes.lock().unwrap().is_empty());
    assert_eq!(
        structured_calls.lock().unwrap().as_slice(),
        [("local:struct-pane".to_owned(), "structured msg".to_owned())]
    );
}
#[test]
fn synchronized_frame_hold_and_large_osc52_pocket_provenance() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    let pane_id = "local:osc-pane";
    let (term, _writes, _, _) =
        attach_mock_agent(&mut b, tmp.path(), pane_id, "osc-tok", false, None);

    let bind = || {
        owner_req(
            "vibe.pty.bind",
            json!({"id":pane_id,"frame":true,"client":"tui"}),
        )
    };
    b.handle(&bind()).unwrap();
    let overdue = Instant::now() - std::time::Duration::from_secs(2);
    b.ticked = overdue;
    term.lock().unwrap().feed(b"\x1b[?2026hpartial");
    assert_eq!(b.handle(&bind()).unwrap(), json!({"synchronized":true}));
    assert_eq!(b.ticked, overdue, "bind must defer the periodic tick");
    term.lock().unwrap().feed(b"-complete\x1b[?2026l");
    let ready_frame = b.handle(&bind()).unwrap();
    assert!(
        ready_frame["frame"]
            .as_str()
            .unwrap()
            .contains("partial-complete")
    );

    let big_spontaneous = "S".repeat(70_000);
    term.lock().unwrap().feed(
        format!(
            "\x1b]0;Claude · auth-retry\x07\x1b]52;c;{}\x07",
            STANDARD.encode(&big_spontaneous)
        )
        .as_bytes(),
    );
    let prompt = b
        .handle(&owner_req(
            "pty.osc52.poll",
            json!({"id":pane_id,"policy":0,"cols":100}),
        ))
        .unwrap();
    let serial = prompt["serial"].as_u64().unwrap();
    assert!(prompt["strip"].is_array());
    std::thread::sleep(std::time::Duration::from_millis(320));
    let decided = b
        .handle(&owner_req(
            "pty.osc52.decide",
            json!({"id":pane_id,"policy":0,"serial":serial,"choice":"yes","focused":true}),
        ))
        .unwrap();
    assert_eq!(decided["pocket"], true);
    assert_eq!(decided["pocketRoute"], "file");
    let bound = b
        .handle(&owner_req(
            "vibe.pty.bind",
            json!({"id":pane_id,"frame":true,"client":"tui"}),
        ))
        .unwrap();
    assert_eq!(bound["entry_id"], decided["entry_id"]);
    assert_eq!(bound["pocket"], true);
    assert_eq!(bound["pocketRoute"], "file");

    b.handle(&owner_req(
        "pty.send",
        json!({"id":pane_id,"client":"tui","cols":80,"rows":24,"text":"y","human":true}),
    ))
    .unwrap();
    let big_personal = "P".repeat(70_000);
    term.lock()
        .unwrap()
        .feed(format!("\x1b]52;c;{}\x07", STANDARD.encode(&big_personal)).as_bytes());
    let polled = b
        .handle(&owner_req(
            "pty.osc52.poll",
            json!({"id":pane_id,"policy":0,"cols":100}),
        ))
        .unwrap();
    assert_eq!(polled["pocket"], true);
    assert_eq!(polled["pocketRoute"], "file");

    let persisted =
        crate::transfer::KarmanStore::open_persisted(tmp.path().join("karman.json")).unwrap();
    let items: Vec<_> = persisted.search(None, None, "").collect();
    assert_eq!(persisted.entries()[1].id, decided["entry_id"]);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].text.len(), 70_000);
    assert_eq!(items[0].provenance.agent_id.as_deref(), Some(pane_id));
    assert_eq!(
        items[0].provenance.terminal_title.as_deref(),
        Some("Claude · auth-retry")
    );
    assert_eq!(items[0].provenance.url.as_deref(), Some("osc52-personal"));
    assert_eq!(items[1].provenance.agent_id.as_deref(), Some(pane_id));
    assert_eq!(
        items[1].provenance.terminal_title.as_deref(),
        Some("Claude · auth-retry")
    );
    assert_eq!(
        items[1].provenance.url.as_deref(),
        Some("osc52-spontaneous")
    );
}

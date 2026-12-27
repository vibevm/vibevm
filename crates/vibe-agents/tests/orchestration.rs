#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{fs, sync::atomic::AtomicBool};
use vibe_agents::{
    launch_seam::StubProcessExecutor, orchestration::*, state_api::rpc::*, teams, trust,
};
const A: Actor = Actor {
    session: "chat:a",
    person: false,
};
const B: Actor = Actor {
    session: "chat:b",
    person: false,
};
struct Fake;
impl Host for Fake {
    fn launch(&self, _: &str, _: &str, _: &Value) -> Result<Launch> {
        Ok(Launch {
            session: B.session.into(),
            incarnation: "process".into(),
            flags: None,
        })
    }
    fn stop(&self, _: &str, _: &str) -> Vec<bool> {
        vec![true, false]
    }
}
fn run(e: &Engine) -> Value {
    e.call(
        A,
        "run_create",
        &json!({"objective":"test","request":"run"}),
    )
    .unwrap()
}
fn engine() -> Engine {
    let mut e = Engine::memory().unwrap();
    e.host = Box::new(Fake);
    run(&e);
    e.call(A, "task_create", &json!({"request":"a","brief":"first"}))
        .unwrap();
    e
}
fn start(e: &Engine) -> Value {
    e.call(A, "worker_start", &json!({"request":"start","item":1}))
        .unwrap()
}
fn tasks(e: &Engine) -> Value {
    e.call(A, "task_list", &json!({})).unwrap()
}
#[test]
fn dag_gates_reset() {
    let e = engine();
    e.call(
        A,
        "task_create",
        &json!({"request":"b","brief":"second","dependencies":["task_1"]}),
    )
    .unwrap();
    assert_eq!(tasks(&e)[1]["suffix_ru"], "ждёт №1");
    assert_eq!(tasks(&e)[1]["suffix"], "waiting on #1");
    for params in [
        json!({"request":"c","id":"task_2","status":"done"}),
        json!({"request":"c","id":"task_1","status":"done","note":"err"}),
    ] {
        assert!(e.call(A, "task_update", &params).is_err())
    }
    let gate = |key| {
        e.call(
            A,
            "gate_create",
            &json!({"request":key,"task":"task_1","question":"go?","options":[1,true]}),
        )
        .unwrap()
    };
    let g = gate("g");
    let h = gate("h");
    assert_eq!(g["options"], json!(["1", "true"]));
    let resolve = |key, id: &Value, answer| {
        e.call(
            A,
            "gate_resolve",
            &json!({"request":key,"id":id["id"],"resolution":answer}),
        )
    };
    resolve("r", &g, "yes").unwrap();
    resolve("s", &g, "yes").unwrap();
    assert!(resolve("t", &g, "no").is_err());
    assert_eq!(tasks(&e)[0]["status"], "waiting_for_you");
    resolve("u", &h, "yes").unwrap();
    e.call(
        A,
        "task_update",
        &json!({"request":"done","id":"task_1","status":"done"}),
    )
    .unwrap();
    assert_eq!(tasks(&e)[1]["status"], "planned");
    assert_eq!(tasks(&e)[1]["ready"], true);
    let plan = e.call(A, "reset", &json!({"tasks":true})).unwrap();
    assert_eq!(plan["exit_code"], 8);
    e.call(
        A,
        "reset",
        &json!({"request":"reset","tasks":true,"apply":plan["plan_hash"]}),
    )
    .unwrap();
    assert_eq!(tasks(&e), json!([]));
}
#[test]
fn launch_once_and_fenced_completion() {
    let e = engine();
    let d = start(&e);
    assert_eq!(d, start(&e));
    assert_eq!(
        d,
        e.call(A, "request_show", &json!({"request":"start"}))
            .unwrap()
    );
    let mut mail = json!({"request":"send","dispatch":d["dispatch"],"task":d["task"],"type":"worker_done","subject":"finished","body":"ok","outcome":"failed"});
    assert!(e.call(A, "send", &mail).is_err());
    let receipt = e.call(B, "send", &mail).unwrap();
    mail["request"] = json!("repeat");
    assert_eq!(receipt, e.call(B, "send", &mail).unwrap());
    assert_eq!(tasks(&e)[0]["suffix"], "attempt failed");
    let stop = e
        .call(
            A,
            "worker_release",
            &json!({"request":"stop","dispatch":d["dispatch"]}),
        )
        .unwrap();
    assert_eq!(stop["exit_code"], 1);
    assert_eq!(stop["state"], "release_unknown");
}
#[test]
fn ask_resume_reply() {
    let e = engine();
    let q=e.call(A,"ask",&json!({"request":"ask","to":B.session,"question":"answer?","wait":true,"timeout_ms":0})).unwrap();
    assert_eq!(q["status"], "timeout");
    assert_eq!(q["timed_out"], true);
    e.call(
        B,
        "reply",
        &json!({"request":"reply","id":q["id"],"body":"yes"}),
    )
    .unwrap();
    let answer = e
        .call(A, "ask", &json!({"resume":q["id"],"timeout_ms":0}))
        .unwrap();
    assert_eq!(answer["answer"], "yes");
    assert!(
        e.call(
            A,
            "send",
            &json!({"request":"bad","to":"run: ","type":"status","subject":"bad"})
        )
        .is_err()
    );
}
#[test]
fn approval_policy() {
    let e = engine();
    let d = start(&e);
    let mut p = json!({"request":"prompt","dispatch":d["dispatch"],"prompt":"p","persist":{"scope":"always","id":"allow_for_session"}});
    assert_eq!(e.call(B, "prompt", &p).unwrap()["session_offered"], false);
    p["request"] = json!("answer");
    assert!(e.call(A, "deny", &p).is_err());
    p["reason"] = json!("reason");
    assert!(e.call(A, "approve", &p).is_err());
    assert_eq!(
        e.call(Actor { person: true, ..A }, "approve", &p).unwrap()["reason"],
        "human decision"
    );
}
#[test]
fn quarantine_and_skew() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("orch.db");
    fs::write(&path, b"corrupt").unwrap();
    fs::write(dir.path().join("orch.db-wal"), b"raw").unwrap();
    let e = Engine::open(dir.path()).unwrap();
    assert!(!e.owner_env_allowed(Some(e.recovered_ms)));
    assert_eq!(
        fs::read(
            dir.path()
                .join(format!("orch.db.corrupt-{}-wal", e.recovered_ms))
        )
        .unwrap(),
        b"raw"
    );
    run(&e);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["orch.db", "orch.db-wal", "orch.db-shm"] {
            assert_eq!(
                fs::metadata(dir.path().join(name))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            )
        }
    }
    drop(e);
    rusqlite::Connection::open(path)
        .unwrap()
        .execute_batch("PRAGMA user_version=500;")
        .unwrap();
    let e = Engine::open(dir.path()).unwrap();
    assert!(e.read_only);
    assert_eq!(
        e.call(A, "run_current", &json!({})).unwrap()["objective"],
        "test"
    );
    assert!(
        e.call(A, "task_create", &json!({"request":"t","brief":"bad"}))
            .is_err()
    );
}
#[test]
fn rollback_on_dispatch_abort() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = Engine::open(dir.path()).unwrap();
    e.host = Box::new(Fake);
    run(&e);
    e.call(A, "task_create", &json!({"request":"t","brief":"one"}))
        .unwrap();
    start(&e);
    rusqlite::Connection::open(dir.path().join("orch.db")).unwrap().execute_batch("CREATE TRIGGER stop_update BEFORE UPDATE ON dispatch_context BEGIN SELECT RAISE(ABORT,'no'); END").unwrap();
    assert!(
        e.call(
            A,
            "task_update",
            &json!({"id":"task_1","request":"done","status":"done"})
        )
        .is_err()
    );
    assert_eq!(tasks(&e)[0]["status"], "in_progress");
}
fn profile(dir: &std::path::Path) -> trust::Profile {
    trust::Profile {
        home: dir.into(),
        claude_dir: None,
        ledger: dir.join("ledger.json"),
    }
}
#[test]
fn trust_exact_consent_and_undo() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let profile = profile(&home);
    let ws = home.join("repo");
    fs::create_dir(&ws).unwrap();
    let path = home.join(".claude.json");
    let plan = profile.claude(&ws, false, None).unwrap();
    assert!(!path.exists());
    fs::write(&path, b"\xef\xbb\xbf{\"other\":1}").unwrap();
    let updated = profile
        .claude(&ws, false, plan["plan_hash"].as_str())
        .unwrap();
    assert_eq!(updated["consent_required"], true);
    profile
        .claude(&ws, false, updated["plan_hash"].as_str())
        .unwrap();
    assert_eq!(profile.entries().len(), 1);
    let undo = profile.claude(&ws, true, None).unwrap();
    profile
        .claude(&ws, true, undo["plan_hash"].as_str())
        .unwrap();
    assert!(profile.entries().is_empty());
    let cfg: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(cfg["other"], 1);
    assert!(cfg["projects"][ws.to_str().unwrap()]["hasTrustDialogAccepted"].is_null());
}
#[test]
fn launch_only() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().canonicalize().unwrap();
    let rules = ws.join("rules");
    fs::write(&rules, "{}").unwrap();
    let mut r = trust::Request {
        workspace: &ws,
        agent: "pi",
        fresh: true,
        global: true,
        repo: None,
        ssh: false,
        qwen_rules: Some(&rules),
        codex_candidate: false,
    };
    assert!(r.prepare(&["--no-approve".into()]).unwrap().args.is_empty());
    r.agent = "qwen";
    let snapshot = r.prepare(&[]).unwrap();
    assert!(snapshot.snapshot.is_some());
    assert_eq!(fs::read_to_string(rules).unwrap(), "{}");
}
#[cfg(unix)]
#[test]
fn team_auth() {
    let env = teams::environment(
        teams::Mode::NativePanes,
        [("SHELL".into(), "/bin/zsh".into())].into(),
        "/shim".as_ref(),
        None,
    )
    .unwrap();
    let team = teams::Team::new(
        env.clone(),
        "/".into(),
        Box::new(StubProcessExecutor {
            running: true,
            stdout: vec![],
            stderr: vec![],
            code: 0,
        }),
    )
    .unwrap();
    let cmd = |token: &str, args: &[&str]| {
        team.command(
            &env["VIBE_TEAM_ID"],
            token,
            "%1",
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            &AtomicBool::new(false),
        )
    };
    let token = &env["VIBE_TEAM_TOKEN"];
    assert_eq!(cmd("bad", &["-V"])["exit_code"], 1);
    assert_eq!(
        cmd(token, &["show-options", "-Av", "default-shell"])["stdout"],
        "/bin/zsh\n"
    );
    assert_eq!(
        cmd(token, &["split-window", "--", "test", "two words", ""])["stdout"],
        "%2\n"
    );
    assert_eq!(
        cmd(token, &["respawn-pane", "-t", "%1", "--", "bad"])["exit_code"],
        1
    );
}
#[test]
fn rpc_auth() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = WorkApi::new(engine(), profile(dir.path()));
    let mut d = Dispatcher::default();
    api.register(&mut d).unwrap();
    d.tokens.launched("test").unwrap();
    let req: Request =
        serde_json::from_value(json!({"id":"x","method":"orch.run_current","authToken":"test"}))
            .unwrap();
    let call = |api: &WorkApi| api.dispatch(&d, &req, &AtomicBool::new(false), |_, _| {});
    assert!(call(&api).is_err());
    api.bind("test", A.session, false);
    assert_eq!(call(&api).unwrap()["objective"], "test");
}

#[test]
fn follow_up_starts_once_and_preserves_unread() {
    let e = engine();
    let first = start(&e);
    e.call(B,"send",&json!({"request":"finish","dispatch":first["dispatch"],"task":first["task"],"type":"worker_done","outcome":"succeeded","subject":"ok","body":"done"})).unwrap();
    let params = json!({"request":"again","to":B.session,"dispatch":first["dispatch"],"type":"status","subject":"more"});
    let next = e.call(A, "send", &params).unwrap();
    assert_ne!(next["dispatch"], first["dispatch"]);
    assert_eq!(next["follow_up"]["attempt"], 2);
    assert_eq!(next, e.call(A, "send", &params).unwrap());
    let inbox = e.call(B, "check", &json!({"peek":true})).unwrap();
    assert_eq!(inbox["items"][0]["subject"], "more");
}
#[test]
fn startup_reconciles_vanished_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = Engine::open(dir.path()).unwrap();
    e.host = Box::new(Fake);
    run(&e);
    e.call(A, "task_create", &json!({"request":"a","brief":"work"}))
        .unwrap();
    let row = start(&e);
    let client = Engine::observer(dir.path()).unwrap();
    assert_eq!(
        client.call(A, "dispatch_show", &json!({"item":1})).unwrap()["context"]["state"],
        "active"
    );
    assert!(
        client
            .call(A, "tick", &json!({"request":"offline"}))
            .is_err()
    );
    drop(client);
    drop(e);
    let e = Engine::open(dir.path()).unwrap();
    let info = e
        .call(A, "worker_show", &json!({"dispatch":row["dispatch"]}))
        .unwrap();
    assert_eq!(info["outcome"], "failed");
    assert_eq!(info["observation"]["attention"], "unverifiable");
    assert_eq!(info["next"], "worker_start");
}
#[test]
fn approval_deltas_are_bounded_and_scoped() {
    let stream = ApprovalStream::default();
    stream.open("a", "one", "run").unwrap();
    stream.open("b", "two", "other").unwrap();
    for i in 0..105 {
        stream.publish(&json!({"run":"run","prompt":i})).unwrap();
    }
    let frames = stream.snapshot("a", "one", "run", &[]).unwrap();
    assert_eq!(frames.len(), 102);
    assert_eq!(frames[0]["dropped"], 5);
    assert_eq!(frames[100]["watermark"], 105);
    assert_eq!(stream.snapshot("b", "two", "other", &[]).unwrap().len(), 2);
}

#[test]
fn dispatch_selectors_and_replacement_guidance() {
    let e = engine();
    let d = start(&e);
    let id = &d["dispatch"];
    let by_id = e
        .call(A, "dispatch_show", &json!({"dispatch":id,"preamble":true}))
        .unwrap();
    assert_eq!(by_id["preamble"], "first");
    assert_eq!(
        by_id,
        e.call(A, "dispatch_show", &json!({"item":1,"preamble":true}))
            .unwrap()
    );
    assert!(
        e.call(A, "dispatch_show", &json!({"item":1,"dispatch":id}))
            .is_err()
    );
    let err=e.call(A,"send",&json!({"request":"mail","type":"status","subject":"more","to":format!("dispatch:{}",id.as_str().unwrap()),"item":1})).unwrap_err();
    assert!(err.to_string().contains("wait for its report"), "{err}");
    assert!(err.to_string().contains("omit --item"));
    let next = json!({"request":"second","brief":"next task"});
    e.call(A, "task_create", &next).unwrap();
    let stop = e
        .call(A, "worker_stop", &json!({"request":"stop","dispatch":id}))
        .unwrap();
    assert_eq!(stop["exit_code"], 1);
    let err=e.call(A,"send",&json!({"request":"mail","type":"status","subject":"more","to":format!("dispatch:{}",id.as_str().unwrap()),"item":2})).unwrap_err().to_string();
    assert!(
        err.contains(
            "worker-start --item 2 --worktree current --agent default --spec \"next task\""
        ),
        "{err}"
    );
    assert!(!err.contains("omit --item"));
}
#[test]
fn mail_is_consumed_even_on_gate_blocked_tick() {
    let e = engine();
    e.call(
        A,
        "gate_create",
        &json!({"request":"gate","task":"task_1","question":"go?"}),
    )
    .unwrap();
    e.call(
        A,
        "send",
        &json!({"request":"mail","type":"status","subject":"waiting"}),
    )
    .unwrap();
    let tick = e.call(A, "tick", &json!({"request":"tick"})).unwrap();
    assert_eq!(tick["mail"]["items"][0]["subject"], "waiting");
    assert_eq!(
        e.call(A, "check", &json!({"peek":true})).unwrap()["items"],
        json!([])
    );
}

#[test]
fn cancel_wait_persists_and_fences_late_replies() {
    let e = engine();
    let q=e.call_until(A,"ask",&json!({"request":"q","question":"continue?","wait":true,"to":B.session,"task":"task_1"}),&AtomicBool::new(true)).unwrap();
    assert_eq!(q["reason"], "connection lost");
    assert_eq!(
        e.call(A, "ask", &json!({"resume":q["id"],"timeout_ms":0}))
            .unwrap()["status"],
        "cancelled"
    );
    assert!(
        e.call(
            B,
            "reply",
            &json!({"request":"late","id":q["id"],"body":"yes"})
        )
        .is_err()
    );
    assert_eq!(tasks(&e)[0]["status"], "planned");
}
#[test]
fn malformed_reports_rollback_and_gate_receipt_records_coercion() {
    let e = engine();
    let d = start(&e);
    for kind in ["escalation", "decision_gate"] {
        let p = json!({"type":kind,"request":"bad","subject":"bad","task":d["task"],"dispatch":d["dispatch"],"payload":false});
        assert!(e.call(B, "send", &p).is_err());
    }
    assert_eq!(e.call(A, "inbox", &json!({})).unwrap()["items"], json!([]));
    let g=e.call(B,"send",&json!({"request":"gate","subject":"go?","type":"decision_gate","payload":{"dispatch":d["dispatch"],"task":d["task"],"question":"go?","options":["yes",false]}})).unwrap();
    assert_eq!(g["coerced"], true);
    assert_eq!(
        e.call(A, "gate_list", &json!({})).unwrap()[0]["options"],
        json!(["yes", "false"])
    );
}
#[test]
fn nested_mailboxes_separate_local_and_remote_prompts() {
    let mut e = engine();
    let d = start(&e);
    struct Remote;
    impl Host for Remote {
        fn launch(&self, _: &str, _: &str, _: &Value) -> Result<Launch> {
            Ok(Launch {
                session: "chat:c".into(),
                incarnation: "second".into(),
                flags: None,
            })
        }
        fn stop(&self, _: &str, _: &str) -> Vec<bool> {
            vec![true]
        }
    }
    e.host = Box::new(Remote);
    let c = Actor {
        session: "chat:c",
        person: false,
    };
    let helper = e
        .call(
            B,
            "worker_start",
            &json!({"request":"second","brief":"work","host":"remote"}),
        )
        .unwrap();
    let stream = ApprovalStream::default();
    let run = e.call(A, "approval_scope", &json!({})).unwrap();
    for actor in [A, B] {
        stream
            .open(actor.session, "s", run.as_str().unwrap())
            .unwrap();
    }
    for (actor, worker) in [(B, &d), (c, &helper)] {
        let prompt = e
            .call(
                actor,
                "prompt",
                &json!({"dispatch":worker["dispatch"],"prompt":"allow?","request":"ask"}),
            )
            .unwrap();
        stream.publish(&prompt).unwrap();
    }
    for (actor, worker) in [(A, &d), (B, &helper)] {
        let approvals = e.call(actor, "approvals", &json!({})).unwrap();
        assert_eq!(approvals.as_array().unwrap().len(), 1);
        assert_eq!(approvals[0]["dispatch"], worker["dispatch"]);
        let rows = e.call(actor, "worker_list", &json!({})).unwrap();
        assert_eq!(rows["items"].as_array().unwrap().len(), 1);
        assert_eq!(rows["items"][0]["id"], worker["dispatch"]);
        let frames = stream
            .snapshot(actor.session, "s", run.as_str().unwrap(), &[])
            .unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[1]["value"]["dispatch"], worker["dispatch"]);
    }
}

#[test]
fn resume_retires_inactive_question_in_storage() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = Engine::open(dir.path()).unwrap();
    e.host = Box::new(Fake);
    run(&e);
    e.call(A, "task_create", &json!({"request":"a","brief":"first"}))
        .unwrap();
    let d = start(&e);
    let q=e.call(B,"ask",&json!({"request":"question","question":"continue?","dispatch":d["dispatch"],"task":d["task"]})).unwrap();
    let stop = json!({"request":"stop-worker","dispatch":d["dispatch"]});
    e.call(A, "worker_stop", &stop).unwrap();
    let result = e
        .call(B, "ask", &json!({"resume":q["id"],"timeout_ms":0}))
        .unwrap();
    assert_eq!(result["status"], "cancelled");
    drop(e);
    let db = rusqlite::Connection::open(dir.path().join("orch.db")).unwrap();
    let data: String = db
        .query_row("SELECT data FROM runs", [], |r| r.get(0))
        .unwrap();
    let saved: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(saved["mail"][0]["status"], "cancelled");
}

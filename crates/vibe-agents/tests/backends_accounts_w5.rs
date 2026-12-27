#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{collections::VecDeque, io, sync::Arc, time::Duration};
use vibe_agents::{
    HostId,
    accounts::{claude_home::*, rotation::*, usage::*},
    backends::{acp::*, pool::*, registry::*, third_party::*, transport::*},
    launch_seam::*,
};
#[derive(Default)]
struct Peer {
    sent: Vec<Value>,
    queue: VecDeque<Value>,
}
impl Transport for Peer {
    fn send(&mut self, frame: &Value) -> io::Result<()> {
        self.sent.push(frame.clone());
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> io::Result<Value> {
        self.queue.pop_front().ok_or(io::ErrorKind::TimedOut.into())
    }
}
fn reply(id: u64, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn update(body: Value) -> Value {
    json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":body}})
}
fn receive(c: &mut Client<Peer, Agy>, frame: Value) -> Vec<Event> {
    c.transport.queue.push_back(frame);
    c.poll(Duration::from_secs(1)).unwrap()
}
fn connected() -> Client<Peer, Agy> {
    let mut c = Client::new(Peer::default(), Agy);
    assert!(c.open("/").is_err());
    c.initialize().unwrap();
    receive(&mut c, reply(1, json!({"protocolVersion":1})));
    c.open("/").unwrap();
    receive(&mut c, reply(2, json!({"sessionId":"s"})));
    c
}
#[test]
fn lifecycle() {
    let mut c = connected();
    c.prompt("read", &[("image/png", "eA==")]).unwrap();
    assert_eq!(c.transport.sent[2]["params"]["prompt"][1]["type"], "image");
    for method in ["session/request_permission", "elicitation/create"] {
        let events = receive(
            &mut c,
            json!({"jsonrpc":"2.0","id":"req","method":method,"params":{}}),
        );
        assert!(matches!(
            &events[..],
            [Event::Permission(..)] | [Event::Elicitation(..)]
        ));
        c.respond(json!("req"), json!({})).unwrap();
    }
    receive(&mut c, reply(3, json!({"stopReason":"end_turn"})));
    c.fork("s", "/").unwrap();
    receive(&mut c, reply(4, json!({"sessionId":"child"})));
    c.transport.queue.push_back(reply(5, json!({})));
    c.close("child", |_| {}).unwrap();
    assert_eq!(c.active(), Some("s"));
    assert!(c.close("s", |_| {}).is_err());
    assert!(c.active().is_none());
    assert_eq!(c.transport.sent.last().unwrap()["method"], "session/cancel");
    c.resume("s", "/").unwrap();
    receive(&mut c, reply(7, json!({})));
    assert_eq!(c.active(), Some("s"));
}
#[test]
fn parallel_tools_and_compaction() {
    let mut c = connected();
    for id in ["a", "b"] {
        let events = receive(
            &mut c,
            update(
                json!({"sessionUpdate":"tool_call","toolCallId":id,"kind":"execute","status":"in_progress"}),
            ),
        );
        assert_eq!(events.len(), 1);
    }
    receive(
        &mut c,
        update(json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed"})),
    );
    let e = receive(&mut c, update(json!({"sessionUpdate":"usage_update"})));
    assert_eq!(e[0], Event::Background("s".into(), "b".into()));
    c.prompt("/compact", &[]).unwrap();
    for text in ["retrying later", "reply"] {
        receive(
            &mut c,
            update(json!({"sessionUpdate":"agent_message_chunk","content":{"text":text}})),
        );
    }
    assert_eq!(
        receive(&mut c, reply(3, json!({"stopReason":"end_turn"}))),
        [Event::Unconfirmed(3)]
    );
    receive(
        &mut c,
        update(json!({"sessionUpdate":"available_commands_update","availableCommands":[]})),
    );
    assert!(c.prompt("/compact", &[]).is_err());
    assert_eq!(c.transport.sent.len(), 3);
}
fn spec() -> LaunchSpec {
    LaunchSpec {
        program: std::env::current_exe().unwrap().to_str().unwrap().into(),
        args: vec![],
        env: Environment::new(),
        policy: EnvPolicy::Clear,
        cwd: std::env::temp_dir(),
        launch_token: "t".into(),
        host_target: HostId("local".into()),
        prompt: PromptChannel::None,
        stdio: StdioMode::Pipes,
    }
}
fn stub() -> StubProcessExecutor {
    StubProcessExecutor {
        stdout: b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n".to_vec(),
        stderr: vec![],
        code: 0,
        running: false,
    }
}
#[test]
fn framed_stdio_and_watcher() {
    let handler: Handler = Arc::new(|url| url.starts_with("https://example.test/"));
    assert_eq!(
        watch(b"login https://example.test/?token=hidden", &handler),
        Some(SignIn::Routed)
    );
    assert_eq!(watch(&[255], &handler), Some(SignIn::Unreadable));
    let mut t = Stdio::spawn(&stub(), spec(), 32768, handler, Arc::new(|_| {})).unwrap();
    t.send(&json!({})).unwrap();
    t.close_input();
    assert_eq!(t.receive(Duration::from_secs(2)).unwrap()["id"], 1);
}
#[test]
fn structured_sign_in_does_not_reach_transcript() {
    let mut process = stub();
    let frame = update(
        json!({"sessionUpdate":"agent_message_chunk","content":{"text":"Sign in https://example.test/?token=hidden"}}),
    );
    process.stdout = format!("{frame}\n").into_bytes();
    let mut stream = Stdio::spawn(
        &process,
        spec(),
        32768,
        Arc::new(|_| false),
        Arc::new(|_| {}),
    )
    .unwrap();
    let reply = stream.receive(Duration::from_secs(2)).unwrap().to_string();
    assert!(!reply.contains("hidden") && !reply.contains("example.test"));
}
#[test]
fn shared_process_and_tool_free_pool() {
    let dir = private_folder().unwrap();
    let b = Binding {
        home: dir.path(),
        version: "1",
        account: "a",
        revision: 2,
        auth_signature: "sig",
    };
    let mut pool = Servers::default();
    let a = pool
        .lease(spec(), &b, |s| {
            assert_eq!(s.cwd, dir.path());
            Ok(1)
        })
        .unwrap();
    let mut other = spec();
    other
        .env
        .insert("NO_PROXY".into(), "localhost,127.0.0.1".into());
    other.env.insert("CHAT_ID".into(), "id".into());
    let second = pool.lease(other, &b, |_| panic!()).unwrap();
    assert!(Arc::ptr_eq(&a, &second));
    let mut helpers = Sidecars::default();
    for _ in 0..3 {
        assert!(
            helpers
                .suggest(spec(), &b, "task", |s| {
                    assert_ne!(s.cwd, b.home);
                    let mut p = Peer::default();
                    p.queue.extend([
                        reply(1, json!({"protocolVersion":1})),
                        reply(2, json!({"sessionId":"s"})),
                        update(json!({"sessionUpdate":"tool_call","toolCallId":"x"})),
                    ]);
                    Ok(Client::new(p, Standard))
                })
                .is_err()
        );
    }
    assert_eq!(
        helpers
            .suggest(spec(), &b, "task", |_| panic!())
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
}
#[test]
fn registry_verifies_before_activation() {
    let mut cache = Cache::default();
    let bytes=json!({"agents":[null,{"id":"a","version":"1","distribution":{"binary":{"linux-x86_64":{"archive":"https://example.test/a","sha256":"A".repeat(64)}}}}]}).to_string().into_bytes();
    let p = cache.lookup(0, |_| Ok((200, bytes))).unwrap()[0].clone();
    assert_eq!(cache.lookup(10, |_| panic!()).unwrap().len(), 1);
    assert_eq!(cache.lookup(3600000, |_| Ok((500, vec![]))).unwrap()[0], p);
    assert!(
        p.install(Consent::Install, |_| Ok(vec![1]), |_, _| panic!())
            .is_err()
    );
    let mut unsigned = p;
    unsigned.sha256 = None;
    assert!(
        unsigned
            .install(Consent::Install, |_| panic!(), |_, _| panic!())
            .is_err()
    );
    unsigned
        .install(
            Consent::Apply(&unsigned.hash()),
            |_| Ok(vec![1]),
            |_, _| Ok(()),
        )
        .unwrap();
}
#[test]
fn sandbox_and_discovery() {
    let mut s = spec();
    s.env.insert("QWEN_ALLOW_ALL".into(), "1".into());
    let adapter = Adapter::qwen(vec![s.program.clone().into()], (1, 0, 0), (2, 0, 0));
    let p = adapter
        .prepare(s, (2, 0, 0), Sandbox::Full, TeamPolicy::default(), true)
        .unwrap();
    let dir = p.spec().cwd.clone();
    assert!(dir.is_dir());
    assert_eq!(p.sandbox(), Sandbox::Ask);
    assert!(!p.spec().env.contains_key("QWEN_ALLOW_ALL"));
    drop(p);
    assert!(!dir.exists());
    let p = adapter
        .prepare(
            spec(),
            (2, 0, 0),
            Sandbox::Full,
            TeamPolicy::default(),
            false,
        )
        .unwrap();
    assert_eq!(p.sandbox().saved(), Sandbox::Ask);
    assert!(p.sandbox().switch(Sandbox::Auto).is_err());
    assert!(p.spawn(&stub(), TeamPolicy { block_full: true }).is_err());
}
fn account(id: &str) -> Account {
    Account {
        id: id.into(),
        label: id.into(),
        runtime: "local".into(),
        paused: false,
        subscription: true,
        authenticated_ms: 1,
        signed_out_ms: None,
        cooldown_ms: 0,
        windows: vec![],
    }
}
fn cut() -> Cut {
    Cut {
        source: "work".into(),
        observed_ms: 5,
        reset_ms: 99999,
        verified_subscription: true,
    }
}
fn window() -> Window {
    Window {
        name: "daily".into(),
        remaining: 1,
        measured_ms: 3,
        fresh_until_ms: 1000,
        reset_ms: Some(50000),
    }
}
#[test]
fn guarded_rotation_and_release() {
    let mut personal = account("personal");
    personal.windows.push(window());
    let mut r = Registry::new(
        "claude",
        vec![account("work"), account("other"), personal],
        "work",
    )
    .unwrap();
    assert!(r.plan(&cut(), 10).is_none());
    r.automatic = true;
    assert!(r.move_down("work"));
    assert!(r.move_up("work"));
    let p = r.plan(&cut(), 10).unwrap();
    assert_eq!(p.destination(), "personal");
    assert!(r.commit(p, 15010).is_none());
    assert_eq!(r.active().cooldown_ms, 0);
    let p = r.plan(&cut(), 10).unwrap();
    let c = r.commit(p, 11).unwrap();
    assert_eq!(
        c.render(false, "14:05"),
        "account: work → personal · limit until 14:05"
    );
    let chat = LiveChat {
        home: "work",
        live: true,
        turning: false,
        background: false,
        wake_pending: false,
    };
    let rev = r.revision();
    assert!(chat.release(&r, rev, None));
    r.manual("work", 12);
    assert!(!chat.release(&r, rev, None));
    assert!(!TerminalPolicy::default().restart(false));
}
#[test]
fn manual_pick_wins() {
    let mut r = Registry::new(
        "managed",
        vec![account("work"), account("a"), account("b")],
        "work",
    )
    .unwrap();
    r.automatic = true;
    r.pause("b", true);
    let p = r.plan(&cut(), 6).unwrap();
    r.manual("b", 7);
    assert!(r.commit(p, 8).is_none());
    assert_eq!(r.active().id, "b");
    r.manual("work", 9);
    assert!(r.plan(&cut(), 10).is_none());
}
#[test]
fn sweep_backoff() {
    let mut s = Sweep::default();
    let rows = || vec![("agy".into(), 0, "v".into(), cut()); 2];
    assert_eq!(s.due(10, rows())["agy"].len(), 1);
    assert!(s.due(10010, rows()).is_empty());
    s.failed("agy", 10010);
    assert!(s.due(20010, rows()).is_empty());
    assert_eq!(s.due(70010, rows()).len(), 1);
    assert_eq!(s.agy_busy("agy", cut(), false, 70010), Busy::Inconclusive);
}
#[test]
fn managed_home_route_and_staging() {
    let dir = private_folder().unwrap();
    let mut h = Homes::new(dir.path()).unwrap();
    let home = h.register("work", "Work", "one").unwrap();
    assert!(h.register("other", "Other", "ONE").is_err());
    assert!(!h.shared_history);
    let mut s = spec();
    h.apply(&mut s).unwrap();
    assert!(!s.env.contains_key("CLAUDE_CONFIG_DIR"));
    let rev = h.route.begin().unwrap();
    assert!(!h.route.background_ready());
    h.route.settle(rev, Err(false)).unwrap();
    assert!(h.apply(&mut s).is_err());
    let rev = h.route.begin().unwrap();
    assert!(h.route.settle(rev, Ok(Some("work".into()))).unwrap());
    h.apply(&mut s).unwrap();
    assert_eq!(s.env["CLAUDE_CONFIG_DIR"], home.to_str().unwrap());
    h.begin_login("work", true, s, &stub()).unwrap();
    h.finish_login(|stage, active, _| {
        assert_ne!(stage, active);
        assert_eq!(active, home);
        Ok(())
    })
    .unwrap();
    assert!(h.remove("work", true, true).is_err());
}
#[test]
fn reset_consent() {
    assert_eq!(
        reset(true, 1, 1, false, false, true),
        Reset::Confirm("Потратить сброс лимита? Осталось: 1".into())
    );
    assert_eq!(reset(true, 2, 1, true, false, false), Reset::ChooseKind);
    assert_eq!(reset(false, 1, 1, true, true, false), Reset::Denied);
}
#[test]
fn usage_roundtrip() {
    let mut l = Ledger::default();
    for a in ["a", "b"] {
        l.record(
            "p",
            a,
            0,
            Totals {
                input: 4,
                output: 2,
                cost_micros: 9,
                turns: 1,
            },
            [window()],
        );
    }
    let d = private_folder().unwrap();
    let path = d.path().join("usage");
    l.save(&path).unwrap();
    let loaded = Ledger::load(&path);
    assert_eq!(loaded.provider("p").total.input, 8);
    assert_eq!(
        loaded.accounts("p").unwrap()["a"].range(0, 6).cost_micros,
        9
    );
}

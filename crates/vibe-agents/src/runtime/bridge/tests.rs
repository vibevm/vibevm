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

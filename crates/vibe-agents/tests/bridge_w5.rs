#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{path::Path, time::UNIX_EPOCH};
use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};
fn open(dir: &Path) -> Bridge {
    Bridge::new_with_state(dir, "owner", Limit::resolve(None).unwrap()).unwrap()
}
fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}
fn rpc(b: &mut Bridge, method: &str, params: Value) -> Value {
    b.dispatch(
        serde_json::from_value(
            json!({"id":"test","authToken":"owner","method":method,"params":params}),
        )
        .unwrap(),
    )
}
fn ok(b: &mut Bridge, method: &str, p: Value) -> Value {
    let reply = rpc(b, method, p);
    assert_eq!(reply["ok"], true, "{method}: {reply}");
    reply["result"].clone()
}
fn chat(b: &mut Bridge, dir: &Path) -> Value {
    ok(
        b,
        "sessions.create",
        json!({"kind":"in_chat","provider":"claude","workspace":dir,"handle":"saved-xyz"}),
    )
}
fn send(s: &Value) -> Value {
    json!({"id":s["id"],"fence":s["fence"],"op":"first","timestamp_ms":now()-1000,"event":{"Send":{"prompt":{"role":"user","blocks":[{"kind":"Text","text":"test prompt token=hidden123"}]}}}})
}
fn private(path: &Path) {
    assert!(path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
}
#[test]
fn replay_search_resume_and_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let s = chat(&mut b, dir.path());
    let id = &s["id"];
    ok(&mut b, "sessions.append", send(&s));
    let turn = json!({"id":id,"fence":1,"timestamp_ms":now()-500,"op":"reply","event":{"Output":"durable reply"},"metrics":{"usage":{"cost_micros":120000,"input":500,"output":99,"turns":1},"added":42,"removed":3}});
    assert_eq!(ok(&mut b, "sessions.append", turn.clone())["seq"], 2);
    assert_eq!(
        ok(&mut b, "sessions.append", turn.clone())["replayed"],
        true
    );
    assert_eq!(
        ok(&mut b, "sessions.resume", json!({"id":id}))["detached"],
        false
    );
    drop(b);
    private(&dir.path().join("sessions.db"));
    let mut b = open(dir.path());
    let rows = ok(&mut b, "sessions.search", json!({"query":"prompt durable"}));
    assert!(!rows.to_string().contains("hidden123"));
    let e = &rows["sessions"][0];
    assert_eq!(e["id"], *id);
    assert_eq!(e["cents"], 12);
    assert_eq!(e["diff"], "+42 −3");
    let resumed = ok(&mut b, "sessions.resume", json!({"id":id}));
    assert_eq!(resumed["detached"], true);
    assert_eq!(resumed["session"]["handles"][0], "saved-xyz");
    assert_eq!(
        rpc(&mut b, "sessions.append", turn)["error"]["code"],
        "stale_writer"
    );
    let page = ok(&mut b, "sessions.journal", json!({"id":id,"limit":1}));
    assert_eq!(page["more"], true);
    let last = ok(
        &mut b,
        "sessions.journal",
        json!({"id":id,"after":page["boundary"]}),
    );
    assert_eq!(last["events"][0]["Output"], "durable reply");
    assert_eq!(last["more"], false);
    let spend = ok(&mut b, "sessions.spend_summary", json!({}));
    assert_eq!(spend["week"]["usage"]["cost_micros"], 120000);
    assert_eq!(spend["month"]["added"], 42);
    assert_eq!(
        ok(&mut b, "accounts.usage", json!({"provider":"claude"}))["provider"]["total"]["input"],
        500
    );
}
#[test]
fn rotate_release_idle_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let untouched = dir.path().join(".claude");
    std::fs::create_dir(&untouched).unwrap();
    std::fs::write(untouched.join("sentinel"), "original").unwrap();
    for id in ["work", "personal"] {
        ok(
            &mut b,
            "accounts.register",
            json!({"id":id,"provider":"claude","label":id,"automatic":true,"subscription":true}),
        );
    }
    let prior = ok(&mut b, "accounts.claude_home", json!({"id":"personal"}));
    assert_eq!(prior["shared_history"], false);
    assert_eq!(
        prior["CLAUDE_CONFIG_DIR"],
        json!(dir.path().canonicalize().unwrap().join("claude-personal"))
    );
    ok(
        &mut b,
        "accounts.claude_home",
        json!({"id":"personal","shared_history":true}),
    );
    let idle = chat(&mut b, dir.path());
    let busy = chat(&mut b, dir.path());
    ok(&mut b, "sessions.append", send(&busy));
    ok(
        &mut b,
        "accounts.reorder",
        json!({"provider":"claude","id":"personal","direction":"up"}),
    );
    let cut = json!({"provider":"claude","source":"work","reset_ms":now()+600000,"local_time":"14:05","verified_subscription":true,"ru":true});
    ok(
        &mut b,
        "accounts.pause",
        json!({"provider":"claude","id":"personal","paused":true}),
    );
    assert_eq!(rpc(&mut b, "accounts.rotate", cut.clone())["ok"], false);
    ok(
        &mut b,
        "accounts.pause",
        json!({"provider":"claude","id":"personal","paused":false}),
    );
    let rotated = ok(&mut b, "accounts.rotate", cut);
    assert_eq!(
        rotated["card"]["message"],
        "аккаунт: work → personal · лимит до 14:05"
    );
    assert_eq!(rotated["released"], json!([idle["id"]]));
    assert_eq!(
        ok(&mut b, "sessions.journal", json!({"id":idle["id"]}))["events"][0]["Preview"],
        rotated["card"]["message"]
    );
    ok(
        &mut b,
        "accounts.pause",
        json!({"provider":"claude","id":"work","paused":true}),
    );
    drop(b);
    private(&dir.path().join("accounts.json"));
    let mut b = open(dir.path());
    let state = ok(&mut b, "accounts.list", json!({"provider":"claude"}));
    assert_eq!(state["active"], "personal");
    assert_eq!(state["accounts"][0]["id"], "personal");
    assert_eq!(state["accounts"][1]["paused"], true);
    assert_eq!(
        ok(&mut b, "accounts.claude_home", json!({"id":"personal"}))["shared_history"],
        true
    );
    assert_eq!(
        std::fs::read_to_string(untouched.join("sentinel")).unwrap(),
        "original"
    );
    assert_eq!(std::fs::read_dir(untouched).unwrap().count(), 1);
    assert_eq!(
        ok(&mut b, "accounts.reset_grant", json!({"remaining":2}))["message"],
        "Spend a limit reset? Remaining: 2"
    );
}
#[test]
fn local_backend_capabilities() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    assert_eq!(
        ok(&mut b, "backends.acp_status", json!({}))["protocolVersion"],
        1
    );
    assert_eq!(
        ok(&mut b, "backends.third_party_specs", json!({}))["qwen"]["args"][0],
        "--acp"
    );
    let catalog = json!([{"id":"demo","version":"1","distribution":{"binary":{"linux":{"archive":"https://example.invalid/demo"}}}}]);
    assert_eq!(
        ok(
            &mut b,
            "backends.registry_lookup",
            json!({"catalog":catalog})
        )["plans"][0]["agent"],
        "demo"
    );
}

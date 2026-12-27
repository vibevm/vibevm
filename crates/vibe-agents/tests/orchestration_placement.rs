#![deny(unsafe_code)]
use serde_json::{Value, json};
use vibe_agents::orchestration::*;

struct Paired;
impl Host for Paired {
    fn launch(&self, id: &str, _: &str, p: &Value) -> Result<Launch> {
        if !matches!(p["host"].as_str(), Some("local" | "paired")) {
            return Err(Error::Invalid("untrusted_host"));
        }
        Ok(Launch {
            session: format!("chat:{id}"),
            incarnation: id.into(),
            flags: None,
        })
    }
    fn stop(&self, _: &str, _: &str) -> Vec<bool> {
        vec![true]
    }
}
fn actor(session: &str) -> Actor<'_> {
    Actor {
        session,
        person: false,
    }
}
fn worker(row: &Value) -> Actor<'_> {
    actor(row["session"].as_str().unwrap())
}
#[test]
fn mixed_placement_approvals_are_bounded_and_manager_scoped() {
    let mut e = Engine::memory().unwrap();
    e.host = Box::new(Paired);
    let manager = actor("chat:lead");
    e.call(
        manager,
        "run_create",
        &json!({"objective":"test","request":"run"}),
    )
    .unwrap();
    let start = |who: Actor, host: &str, id: usize| {
        e.call(who,"worker_start",&json!({"request":format!("launch{id}"),"host":host,"brief":format!("task{id}"),"worktree":"current"}))
    };
    assert!(start(manager, "../invalid", 8).is_err());
    assert!(start(manager, "unknown", 9).is_err());
    let hosts = ["local", "paired", "local", "paired"];
    let rows: Vec<_> = hosts
        .iter()
        .enumerate()
        .map(|(i, h)| start(manager, h, i).unwrap())
        .collect();
    let nested = worker(&rows[0]);
    let other = start(nested, "paired", 4).unwrap();
    let stream = ApprovalStream::default();
    let scope = e.call(manager, "approval_scope", &json!({})).unwrap();
    let run = scope.as_str().unwrap();
    for who in [manager, nested] {
        stream.open(who.session, "sub", run).unwrap();
    }
    let prompt = |row: &Value, i: usize| {
        let event=e.call(worker(row),"prompt",&json!({"request":format!("ask{i}"),"prompt":format!("p{i}"),"dispatch":row["dispatch"]})).unwrap();
        assert_eq!(event["host"], row["host"]);
        stream.publish(&event).unwrap();
    };
    for i in 0..300 {
        prompt(&rows[if i < 10 { i % 2 } else { 2 + i % 2 }], i);
    }
    prompt(&other, 300);
    for (i, row) in rows.iter().enumerate().skip(2) {
        e.call(worker(row),"send",&json!({"request":format!("end{i}"),"dispatch":row["dispatch"],"task":row["task"],"type":"worker_done","subject":"finished","body":"ok","outcome":"succeeded"})).unwrap();
    }
    e.call(
        manager,
        "send",
        &json!({"request":"plain","type":"status","subject":"unrelated"}),
    )
    .unwrap();
    let list = e.call(manager, "worker_list", &json!({})).unwrap();
    assert_eq!(list["items"].as_array().unwrap().len(), 4);
    for (i, row) in rows.iter().enumerate() {
        let entry = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == row["dispatch"])
            .unwrap();
        assert_eq!(entry["host"], hosts[i]);
        assert_eq!(entry["ended"].is_number(), i >= 2);
    }
    for (who, count) in [(manager, 100), (nested, 1)] {
        let result = e.call(who, "approvals", &json!({})).unwrap();
        let approvals = result.as_array().unwrap();
        assert_eq!(approvals.len(), count);
        let frames = stream.snapshot(who.session, "sub", run, approvals).unwrap();
        assert_eq!(
            frames.iter().filter(|v| v["frame"] == "entry").count(),
            count
        );
        for frame in frames.iter().filter_map(|f| f.get("value")) {
            assert_eq!(frame["manager"], who.session);
        }
        if count == 1 {
            assert_eq!(approvals[0]["dispatch"], other["dispatch"]);
            continue;
        }
        for (i, v) in approvals[..10].iter().enumerate() {
            assert_eq!(v["prompt"], format!("p{i}"));
            assert_eq!(v["status"], "pending");
            assert_eq!(v["host"], hosts[i % 2]);
        }
        assert!(
            approvals[10..]
                .iter()
                .all(|v| v["status"] == "ended_with_worker" && v["closed"].is_number())
        );
        assert!(
            approvals[10..]
                .windows(2)
                .all(|pair| pair[0]["closed"].as_i64() >= pair[1]["closed"].as_i64())
        );
    }
}

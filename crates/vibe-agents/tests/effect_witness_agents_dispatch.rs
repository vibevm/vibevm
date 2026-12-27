#![deny(unsafe_code)]
use serde_json::{Value, json};
use vibe_agents::orchestration::*;
struct Local(bool);
impl Host for Local {
    fn launch(&self, id: &str, _: &str, _: &Value) -> Result<Launch> {
        if self.0 {
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        Ok(Launch {
            session: "worker".into(),
            incarnation: id.into(),
            flags: None,
        })
    }
    fn stop(&self, _: &str, _: &str) -> Vec<bool> {
        vec![true]
    }
}
const LEAD: Actor = Actor {
    session: "lead",
    person: false,
};
const WORKER: Actor = Actor {
    session: "worker",
    person: false,
};
fn engine(s: Value) -> Engine {
    let mut e = Engine::memory().unwrap();
    e.host = Box::new(Local(false));
    e.policy = Policy::from_settings(&s);
    e.call(
        LEAD,
        "run_create",
        &json!({"request":"objective","objective":"test"}),
    )
    .unwrap();
    e
}
fn start(e: &Engine) -> Result<Value> {
    e.call(
        LEAD,
        "worker_start",
        &json!({"request":"spec","spec":"work"}),
    )
}
#[test]
// effect-witness: SET-ORCHESTRATION-WORKER-NESTING-LIMIT
fn nesting() {
    for (limit, expected) in [(0, 4), (1, 1), (2, 2), (6, 6), (64, 64), (65, 4)] {
        let e = engine(json!({"worker_nesting_limit":limit}));
        assert_eq!(e.policy.worker_nesting_limit, expected);
        assert_eq!(start(&e).unwrap()["session"], "worker");
    }
}
#[test]
// effect-witness: SET-ORCHESTRATION-COORDINATOR-APPROVALS
fn approvals() {
    for on in [false, true] {
        let e = engine(json!({"coordinator_approvals":on}));
        let w = start(&e).unwrap();
        let p = json!({"request":"dispatch","dispatch":w["dispatch"],"prompt":"file","reason":"reviewed"});
        e.call(WORKER, "prompt", &p).unwrap();
        assert_eq!(e.call(LEAD, "approve", &p).is_ok(), on);
    }
}
#[test]
// effect-witness: SET-ORCHESTRATION-WORKER-AUTO-RELEASE
fn release() {
    for on in [false, true] {
        let e = engine(json!({"worker_auto_release":on}));
        let w = start(&e).unwrap();
        e.call(WORKER,"send",&json!({"request":"dispatch","dispatch":w["dispatch"],"task":w["task"],"subject":"finished","body":"done","type":"worker_done","outcome":"succeeded"})).unwrap();
        let list = e.call(LEAD, "worker_list", &json!({})).unwrap();
        let worker = &list["items"][0];
        assert_eq!(worker["state"], "reclaimable");
        assert_eq!(worker["deadline"].is_number(), on);
    }
}

#[test]
// effect-witness: SET-ORCHESTRATION-WORKER-BOOT-TIMEOUT
fn boot_timeout() {
    for millis in [40, 600_000] {
        let mut e = engine(json!({"worker_boot_timeout":millis}));
        e.host = Box::new(Local(true));
        let result = start(&e);
        if millis == 40 {
            assert!(matches!(result, Err(Error::Invalid("worker_boot_timeout"))));
        } else {
            assert_eq!(result.unwrap()["session"], "worker");
        }
    }
}

#[test]
fn boot_timeout_bounds() {
    assert_eq!(Policy::default().worker_boot_timeout, 600_000);
    let read =
        |n: u64| Policy::from_settings(&json!({"worker_boot_timeout":n})).worker_boot_timeout;
    let max = i64::MAX as u64;
    assert_eq!(
        [read(0), read(1), read(max), read(max + 1)],
        [600_000, 1, max, 600_000]
    );
}

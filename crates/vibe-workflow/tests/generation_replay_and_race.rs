use serde_json::{Value, json};
use specmark::spec;
use std::{fs, path::Path, process::Command, sync::Barrier};
use vibe_safefs::Project;
use vibe_workflow::{
    error::{WorkflowErrorCode::*, WorkflowRefusal},
    portable::Bundle,
    state::{MutationRequest, Store, session_id, sha256},
};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
type Result<T> = std::result::Result<T, WorkflowRefusal>;
const START: &str = r#"{"args":{"control_level":"strict","creation_key":"pilot","destination_id":"private","storage":"private","track":"bridge"},"expected_predecessor":null,"issued_generation":null,"op":"start","schema":1,"session_id":"ID"}"#;
fn open(path: &Path) -> Project {
    Project::open(path).unwrap()
}
fn ack(id: &str, n: u64, path: &Path) -> (MutationRequest, Vec<u8>) {
    let bytes = fs::read(path).unwrap();
    (
        request(
            id,
            n,
            "next",
            json!({"action":"ack","evidence_sha256":sha256(&bytes)}),
        ),
        bytes,
    )
}
fn proof(id: &str, n: u64, path: &Path) -> (MutationRequest, Vec<u8>) {
    let bytes = fs::read(path).unwrap();
    (
        request(
            id,
            n,
            "decide",
            json!({"actor":"human","expected_manifest_sha256":sha256(b"manifest"),"proof_sha256":sha256(&bytes)}),
        ),
        bytes,
    )
}
fn request(id: &str, n: u64, op: &str, args: Value) -> MutationRequest {
    serde_json::from_value(json!({"schema":1,"session_id":id,"expected_predecessor":"inspect","issued_generation":n,"op":op,"args":args})).unwrap()
}
fn initial(id: &str) -> Result<(Bundle, Value)> {
    let workflow = format!(
        r#"schema = 1
session_id = "{id}"
track = "bridge"
control_level = "strict"
step_id = "inspect"
base_revision = "abc"
outcome = "issue-prompt"
repair_history = []
max_retries = 3
[prompt]
session_id = "{id}"
step_id = "inspect"
title = "Inspect"
body = "Inspect the policy"
read_files = ["policy.md"]
write_area = []
expected_evidence = []
gate_class = "routine"
"#
    );
    Ok((
        Bundle::from([
            ("workflow.toml".into(), workflow.into_bytes()),
            (
                "candidates.toml".into(),
                b"schema=1\ncandidates=[]".to_vec(),
            ),
        ]),
        json!({"session_id":id}),
    ))
}
fn forbidden(_: Option<&Bundle>) -> Result<(Bundle, Value)> {
    panic!("executed replayed or refused request")
}
fn installed(s: &str) {
    if s == "installed" {
        panic!("simulated process loss after install")
    }
}
fn committed(s: &str) {
    if s == "committed" {
        panic!("simulated process loss after commit")
    }
}
fn same(a: &Value, b: &Value) {
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_vec(a).unwrap(),
        serde_json::to_vec(b).unwrap()
    );
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
fn generation_replay_and_race() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(path)
            .status()
            .unwrap()
            .success()
    );
    fs::write(path.join(".gitignore"), ".vibe/\n").unwrap();
    let id = session_id("pilot").unwrap();
    let text = START.replace("ID", &id);
    let start: MutationRequest = serde_json::from_str(&text).unwrap();
    assert_eq!(start.canonical_bytes().unwrap(), text.as_bytes());
    let p = open(path);
    assert_eq!(
        Store::new(&p).status(&id).unwrap_err().code,
        SessionNotFound
    );
    assert!(!path.join(".vibe").exists());
    assert!(
        std::panic::catch_unwind(|| Store::new(&p).with_checkpoint(installed).transact(
            &start,
            0,
            None,
            |_| initial(&id)
        ))
        .is_err()
    );
    let p = open(path);
    assert_eq!(
        Store::new(&p).status(&id).unwrap_err().code,
        SessionNotFound
    );
    drop(Store::new(&p).transact(&start, 0, None, forbidden).unwrap());
    let p = open(path);
    let store = Store::new(&p);
    let original = json!({"generation":1,"session_id":id});
    same(
        &store.transact(&start, 0, None, forbidden).unwrap(),
        &original,
    );
    let changed = serde_json::from_str(&text.replace("strict", "yolo")).unwrap();
    assert_eq!(
        store
            .transact(&changed, 0, None, forbidden)
            .unwrap_err()
            .code,
        InvalidState
    );
    let mut bad: Value = serde_json::from_str(&text).unwrap();
    bad["args"]["filename"] = "private.txt".into();
    assert!(serde_json::from_value::<MutationRequest>(bad).is_err());
    let first = path.join("first");
    let copy = path.join("copy");
    fs::write(&first, b"acquired").unwrap();
    fs::copy(&first, &copy).unwrap();
    let (a, bytes) = ack(&id, 1, &first);
    let update = |b: Option<&Bundle>| Ok((b.unwrap().clone(), json!({"acknowledged":bytes})));
    assert!(
        std::panic::catch_unwind(|| Store::new(&p)
            .with_checkpoint(installed)
            .transact(&a, 1, None, update))
        .is_err()
    );
    let p = open(path);
    let store = Store::new(&p);
    assert_eq!(store.status(&id).unwrap()["generation"], 1);
    let original = store.transact(&a, 1, None, forbidden).unwrap();
    same(
        &original,
        &store
            .transact(&ack(&id, 1, &copy).0, 1, None, forbidden)
            .unwrap(),
    );
    fs::write(&first, b"corrected").unwrap();
    assert_eq!(
        store
            .transact(&ack(&id, 1, &first).0, 2, None, forbidden)
            .unwrap_err()
            .code,
        StalePredecessor
    );
    let (d, bytes) = proof(&id, 2, &first);
    assert!(
        std::panic::catch_unwind(|| Store::new(&p).with_checkpoint(committed).transact(
            &d,
            2,
            None,
            |b| {
                let mut b = b.unwrap().clone();
                b.insert("receipt.json".into(), bytes);
                Ok((b, json!({"decision":"recorded"})))
            }
        ))
        .is_err()
    );
    let p = open(path);
    let store = Store::new(&p);
    let status = store.status(&id).unwrap();
    assert_eq!(status["generation"], 3);
    assert_eq!(status["prompt"]["title"], "Inspect");
    assert!(status.get("decision").is_none());
    fs::copy(&first, &copy).unwrap();
    same(
        &store
            .transact(&proof(&id, 2, &copy).0, 2, None, forbidden)
            .unwrap(),
        &json!({"decision":"recorded","generation":3}),
    );
    fs::write(&first, b"different proof").unwrap();
    assert_eq!(
        store
            .transact(&proof(&id, 2, &first).0, 3, None, forbidden)
            .unwrap_err()
            .code,
        StalePredecessor
    );
    let barrier = Barrier::new(2);
    let race = |f: &Path| {
        let (req, bytes) = ack(&id, 3, f);
        barrier.wait();
        store.transact(&req, 3, None, |b| {
            Ok((b.unwrap().clone(), json!({"winner":sha256(&bytes)})))
        })
    };
    let (a, b) = std::thread::scope(|s| {
        let h = s.spawn(|| race(&first));
        (race(&copy), h.join().unwrap())
    });
    let (win, lose) = if a.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(win.unwrap()["generation"], 4);
    assert_eq!(lose.unwrap_err().code, ConcurrentAdvance);
    let root = path.join(".vibe/workflows").join(id);
    let mut names = fs::read_dir(root.join("generations"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["1", "2", "3", "4"]);
}

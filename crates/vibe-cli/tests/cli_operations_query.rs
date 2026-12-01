use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use vibe_test_support::UserScratch;
use vibe_wire::generated::operation_record::{OperationRecord, State};

#[path = "../src/cli/operations.rs"]
mod operations;

struct History {
    user: UserScratch,
    home: PathBuf,
    machine: String,
}
impl History {
    fn new() -> Self {
        let user = UserScratch::new();
        fs::create_dir_all(user.settings.join("operations")).unwrap();
        let home = user.settings.canonicalize().unwrap();
        Self {
            user,
            home,
            machine: vibe_lifecycle::LeaseHolder::current().machine,
        }
    }
    fn dir(&self) -> PathBuf {
        self.home.join("operations")
    }
    fn plant(&self, id: &str, state: &str, machine: &str, pid: u32, started: &str) -> PathBuf {
        let done = state == "finished";
        let value = json!({"protocol":"vibe-operation/1","id":id,"state":state,"machine":machine,"home":self.home,"cwd":self.home,"pid":pid,"argv":["--json","install"],"invoked_by":null,"started":started,"ended":done.then_some(started),"exit_code":done.then_some(0),"documents":if done {json!([{"command":"install","ok":true}])} else { json!([]) },"error":null});
        let path = self.dir().join(format!("{id}.json"));
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        path
    }
    fn run(&self, args: &[&str]) -> Output {
        self.user.vibe().args(args).arg("--json").output().unwrap()
    }
    fn query(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}
const DATE: &str = "2026-11-03T10:00:00Z";
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            let b = fs::read(&p).unwrap();
            (p, b)
        })
        .collect()
}

#[test]
fn show_answers_a_record_and_reports_a_dead_running_process_as_lost() {
    let h = History::new();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_vibe"))
        .arg("--version")
        .env("VIBE_SETTINGS", &h.home)
        .spawn()
        .unwrap();
    let pid = child.id();
    assert!(child.wait().unwrap().success());
    h.plant("OPS-LOST", "running", &h.machine, pid, DATE);
    h.plant("OPS-DONE", "finished", &h.machine, pid, DATE);
    h.plant("OPS-FAR", "running", "another-machine", pid, DATE);
    let before = snapshot(&h.dir());
    assert_eq!(
        h.query(&["operations", "show", "OPS-LOST"])["state"],
        "lost"
    );
    let done = h.query(&["operations", "show", "OPS-DONE"]);
    assert_eq!(done["state"], "finished");
    assert_eq!(done["documents"], json!([{"command":"install","ok":true}]));
    assert_eq!(
        h.query(&["operations", "show", "OPS-FAR"])["state"],
        "running"
    );
    let missing = h.run(&["operations", "show", "NOPE"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("no operation `NOPE` is recorded"));
    assert_eq!(snapshot(&h.dir()), before);
}

#[test]
fn list_answers_every_record_newest_first() {
    let h = History::new();
    for (id, date) in [
        ("B", "2026-11-02T10:00:00Z"),
        ("C", DATE),
        ("A", "2026-11-01T10:00:00Z"),
    ] {
        h.plant(id, "finished", &h.machine, 1, date);
    }
    let before = snapshot(&h.dir());
    let listing = h.query(&["operations", "list"]);
    assert_eq!(listing["protocol"], "vibe-operations/1");
    assert_eq!(listing["home"], h.home.to_str().unwrap());
    assert_eq!(listing["machine"], h.machine);
    let ids: Vec<_> = listing["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["C", "B", "A"]);
    assert_eq!(
        h.query(&["--operation-id", "unused", "ops", "list"]),
        listing
    );
    assert_eq!(snapshot(&h.dir()), before);
    assert!(!h.home.join(".vibe/operation-unused.lock").exists());
}

#[test]
fn invalid_history_is_reported_without_mutation() {
    let h = History::new();
    let path = h.plant("BAD", "finished", &h.machine, 1, DATE);
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    h.plant("GOOD", "finished", &h.machine, 1, DATE);
    let refuse = || {
        let before = snapshot(&h.dir());
        for args in [vec!["ops", "show", "BAD"], vec!["ops", "list"]] {
            let o = h.run(&args);
            assert!(!o.status.success());
            assert!(o.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&o.stderr).contains("cannot read the operation record")
            );
        }
        assert_eq!(snapshot(&h.dir()), before);
    };
    fs::write(&path, b"not JSON").unwrap();
    refuse();
    for (field, val) in [
        ("protocol", json!("other")),
        ("id", json!("GOOD")),
        ("home", json!("foreign")),
        ("cwd", json!("relative")),
        ("started", json!("bad date")),
        ("ended", Value::Null),
        ("exit_code", json!(130)),
        ("state", json!("running")),
    ] {
        let mut bad = original.clone();
        bad[field] = val;
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        refuse();
    }
    #[cfg(unix)]
    {
        let target = h.home.join("outside");
        fs::write(&target, serde_json::to_vec(&original).unwrap()).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        refuse();
        assert_eq!(fs::read_link(path).unwrap(), target);
    }
}

#[test]
fn unknown_liveness_does_not_license_retry() {
    let h = History::new();
    let p = h.plant("UNKNOWN", "running", &h.machine, std::process::id(), DATE);
    let before = fs::read(&p).unwrap();
    let r: OperationRecord = serde_json::from_slice(&before).unwrap();
    assert_eq!(
        operations::observed_with(r.clone(), &h.machine, |_| None),
        r
    );
    assert_eq!(
        operations::observed_with(r.clone(), "remote", |_| panic!("remote PID probed")).state,
        State::Running
    );
    assert_eq!(h.query(&["ops", "show", "UNKNOWN"])["state"], "running");
    assert_eq!(fs::read(p).unwrap(), before);
}

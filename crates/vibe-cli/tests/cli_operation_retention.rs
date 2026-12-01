//! Starting a new recorded invocation maintains only eligible prior history.
use chrono::{SecondsFormat, TimeDelta, Utc};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Output};
use vibe_test_support::UserScratch;
const OLD: &str = "2000-01-01T00:00:00Z";
struct History {
    user: UserScratch,
    home: PathBuf,
    dir: PathBuf,
}
impl History {
    fn new() -> Self {
        let user = UserScratch::new();
        fs::create_dir_all(user.settings.join("operations")).unwrap();
        let home = user.settings.canonicalize().unwrap();
        Self {
            dir: home.join("operations"),
            home,
            user,
        }
    }
    fn p(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
    fn row(&self, id: &str, state: &str, at: &str) -> Value {
        let terminal = !matches!(state, "running" | "lost");
        json!({"protocol":"vibe-operation/1","id":id,"machine":vibe_lifecycle::LeaseHolder::current().machine,"home":self.home,"cwd":self.home,"state":state,"pid":std::process::id(),"argv":["--json","--operation-id",id,"transfers"],"invoked_by":null,"started":at,"ended":terminal.then_some(at),"exit_code":terminal.then_some(0),"documents":[],"error":null})
    }
    fn write(&self, id: &str, r: &Value) {
        fs::write(self.p(id), serde_json::to_vec(r).unwrap()).unwrap();
    }
    fn plant(&self, id: &str, state: &str, at: &str) {
        self.write(id, &self.row(id, state, at));
    }
    fn cmd(&self, args: &[&str]) -> Output {
        self.user
            .vibe()
            .current_dir(&self.home)
            .args(args)
            .output()
            .unwrap()
    }
    fn run(&self, id: &str) -> Output {
        self.cmd(&["--json", "--operation-id", id, "transfers"])
    }
    fn start(&self, id: &str) {
        let out = self.run(id);
        assert!(out.status.success(), "{out:?}");
    }
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fs::read_dir(&self.dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .map(|p| {
                let bytes = fs::read(&p).unwrap();
                (p, bytes)
            })
            .collect()
    }
}
#[test]
fn age_then_count_applies_to_prior_terminal_records() {
    let h = History::new();
    let now = Utc::now();
    for i in 0..205 {
        h.plant(
            &format!("KEEP-{i:03}"),
            "finished",
            &(now - TimeDelta::minutes(60 + i)).to_rfc3339_opts(SecondsFormat::Secs, true),
        );
    }
    h.plant(
        "OLD-ONE",
        "finished",
        &(now - TimeDelta::days(40)).to_rfc3339(),
    );
    h.plant("STILL-RUNNING", "running", OLD);
    h.start("NEW-ONE");
    let files = h.snapshot();
    assert_eq!(files.len(), 202);
    for i in 0..205 {
        assert_eq!(files.contains_key(&h.p(&format!("KEEP-{i:03}"))), i < 200);
    }
    assert!(!h.p("OLD-ONE").exists());
    assert!(h.p("STILL-RUNNING").exists() && h.p("NEW-ONE").exists());
}

#[test]
fn protected_and_invalid_records_are_not_deletion_authority() {
    let h = History::new();
    h.plant("LOST", "lost", OLD);
    let mut remote = h.row("REMOTE", "running", OLD);
    remote["machine"] = json!("other-machine");
    h.write("REMOTE", &remote);
    let mut bad = h.row("BAD", "finished", OLD);
    bad["ended"] = json!("yesterday");
    h.write("BAD", &bad);
    h.write("MISMATCH", &h.row("VICTIM", "finished", OLD));
    h.plant("HELD", "finished", OLD);
    let project = vibe_safefs::Project::open(&h.home).unwrap();
    let _guard = project.try_lock("operation-HELD.lock").unwrap().unwrap();
    let target = h.home.join("outside");
    fs::write(
        &target,
        serde_json::to_vec(&h.row("LINK", "finished", OLD)).unwrap(),
    )
    .unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, h.p("LINK")).unwrap();
    let before = h.snapshot();
    h.start("NEW");
    for (p, bytes) in before {
        assert_eq!(fs::read(p).unwrap(), bytes);
    }
    assert!(target.exists());
}

#[test]
fn queries_replay_and_refusals_do_not_maintain_history() {
    let h = History::new();
    h.start("DONE");
    h.plant("OLD", "finished", OLD);
    h.plant("RUNNING", "running", OLD);
    h.plant("LOST", "lost", OLD);
    let before = h.snapshot();
    for args in [
        vec!["--json", "--operation-id", "unused", "operations", "list"],
        vec!["--json", "ops", "show", "OLD"],
    ] {
        assert!(h.cmd(&args).status.success());
    }
    h.start("DONE");
    let conflict = h.cmd(&["--json", "--operation-id", "DONE", "--offline", "transfers"]);
    for (out, code) in [
        (conflict, "operation_id_conflict"),
        (h.run("RUNNING"), "operation_running"),
        (h.run("LOST"), "operation_outcome_unknown"),
    ] {
        assert_eq!(out.status.code(), Some(2));
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
            code
        );
    }
    assert_eq!(h.snapshot(), before);
    assert!(!h.home.join(".vibe/operation-unused.lock").exists());
}

#[test]
fn retention_never_deletes_an_owned_replay_candidate() {
    let h = History::new();
    h.plant("OLD", "finished", OLD);
    let original = fs::read(h.p("OLD")).unwrap();
    let project = vibe_safefs::Project::open(&h.home).unwrap();
    let guard = project.try_lock("operation-OLD.lock").unwrap().unwrap();
    h.start("FIRST");
    assert_eq!(fs::read(h.p("OLD")).unwrap(), original);
    drop(guard);
    h.start("OLD");
    assert_eq!(fs::read(h.p("OLD")).unwrap(), original);
    h.start("SECOND");
    assert!(!h.p("OLD").exists());
    assert!(h.home.join(".vibe/operation-OLD.lock").is_file());
}

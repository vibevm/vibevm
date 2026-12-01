//! A Busy response identifies its holder without claiming an unproved invocation.
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};
use vibe_lifecycle::LifecycleLease;
use vibe_test_support::UserScratch;

struct Busy {
    user: UserScratch,
    _project: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    holder: Value,
    _lease: LifecycleLease,
}
impl Busy {
    fn new() -> Self {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        user.init_project(project.path());
        let canonical = project.path().canonicalize().unwrap();
        let text = canonical.to_str().unwrap();
        let root = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text));
        let lease = LifecycleLease::acquire(&root).unwrap();
        let holder =
            serde_json::from_slice(&fs::read(root.join(".vibe/lifecycle.holder.json")).unwrap())
                .unwrap();
        fs::create_dir_all(user.settings.join("operations")).unwrap();
        let home = user.settings.canonicalize().unwrap();
        Self {
            user,
            _project: project,
            root,
            home,
            holder,
            _lease: lease,
        }
    }
    fn record(&self, id: &str) -> Value {
        json!({"protocol":"vibe-operation/1","id":id,"state":"running","home":self.home,"cwd":self.root.canonicalize().unwrap(),"pid":self.holder["pid"],"machine":self.holder["machine"],"started":"2000-01-01T00:00:00Z","ended":null,"exit_code":null,"documents":[],"error":null,"invoked_by":null,"argv":["--json","--operation-id",id,"install","--path",".","--assume-yes"]})
    }
    fn write(&self, id: &str, r: &Value) {
        fs::write(
            self.home.join("operations").join(format!("{id}.json")),
            serde_json::to_vec(r).unwrap(),
        )
        .unwrap();
    }
    fn guard(&self, id: &str) -> vibe_safefs::LockGuard {
        vibe_safefs::Project::open(&self.home)
            .unwrap()
            .try_lock(&format!("operation-{id}.lock"))
            .unwrap()
            .unwrap()
    }
    fn query(&self) -> Value {
        let output = self
            .user
            .vibe()
            .args(["--json", "install", "--path"])
            .arg(&self.root)
            .arg("--assume-yes")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let response: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(response["code"], "project_busy");
        assert_eq!(response["root"], self.root.to_str().unwrap());
        response
    }
    fn expect(&self, op: Option<&str>) {
        let before = self.evidence();
        let response = self.query();
        let mut holder = self.holder.clone();
        holder["operation"] = json!(op);
        assert_eq!(response["holder"], holder);
        assert_eq!(self.evidence(), before);
    }
    fn evidence(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        for dir in [
            self.home.join("operations"),
            self.home.join(".vibe"),
            self.root.join(".vibe"),
        ] {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries {
                    let path = entry.unwrap().path();
                    if path.is_file() {
                        files.insert(path.clone(), fs::read(path).unwrap());
                    }
                }
            }
        }
        files
    }
}

#[test]
fn a_guarded_project_install_is_correlated_to_the_actual_holder() {
    let b = Busy::new();
    b.write("install-a", &b.record("install-a"));
    let _guard = b.guard("install-a");
    b.expect(Some("install-a"));
}

#[test]
fn busy_survives_without_recorded_invocation_or_readable_holder() {
    let b = Busy::new();
    b.expect(None);
    let p = b.root.join(".vibe/lifecycle.holder.json");
    fs::write(&p, b"not json").unwrap();
    assert_eq!(b.query().get("holder"), Some(&Value::Null));
    fs::remove_file(p).unwrap();
    assert_eq!(b.query().get("holder"), Some(&Value::Null));
}

#[test]
fn stale_ambiguous_and_foreign_history_never_names_an_operation() {
    let b = Busy::new();
    let id = "candidate";
    let row = b.record(id);
    b.write(id, &row);
    b.expect(None);
    assert!(!b.home.join(".vibe/operation-candidate.lock").exists());
    let guard = b.guard(id);
    drop(guard);
    b.expect(None);
    let _guard = b.guard(id);
    for (field, val) in [
        ("started", json!("2999-01-01T00:00:00Z")),
        ("pid", json!(0)),
        ("home", json!(b.root)),
        ("machine", json!("other-machine")),
        ("protocol", json!("invalid")),
        ("argv", json!(["install", "--path", b.home])),
        ("argv", json!(["install", "-g", "pkg"])),
        ("argv", json!(["unsupported", "install"])),
    ] {
        let mut r = row.clone();
        r[field] = val;
        b.write(id, &r);
        b.expect(None);
    }
    b.write(id, &row);
    b.write("second", &b.record("second"));
    let _other = b.guard("second");
    b.expect(None);
    fs::write(b.home.join("operations/second.json"), b"broken").unwrap();
    b.expect(None);
}

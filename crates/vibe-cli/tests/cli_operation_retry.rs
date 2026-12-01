//! A repeated invocation can retrieve history, never repeat its effects.
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use vibe_test_support::UserScratch;
const INSTALL: &[&str] = &[
    "--json",
    "--operation-id",
    "history",
    "install",
    "--path",
    ".",
    "--assume-yes",
];
struct Fixture {
    user: UserScratch,
    project: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        user.init_project(project.path());
        fs::create_dir_all(user.settings.join("operations")).unwrap();
        Self { user, project }
    }
    fn path(&self) -> PathBuf {
        self.user.settings.join("operations/history.json")
    }
    fn effect(&self) -> PathBuf {
        self.project.path().join(".vibe/lifecycle.toml")
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.current_dir(self.project.path())
            .env("VIBE_SETTINGS", &self.user.settings)
            .env(vibe_test_support::REGISTRY_CACHE_ENV, &self.user.cache)
            .env(vibe_test_support::SEARCH_CACHE_ENV, &self.user.search_cache)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_INVOKED_BY")
            .env_remove("VIBEVM_HOME")
            .env_remove("VIBEVM_INSTALL_ROOT")
            .stdin(Stdio::null())
            .args(args);
        cmd
    }
    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }
    fn row(&self) -> Value {
        json!({"protocol":"vibe-operation/1","state":"finished","id":"history","machine":vibe_lifecycle::LeaseHolder::current().machine,"home":self.user.settings.canonicalize().unwrap(),"cwd":self.project.path().canonicalize().unwrap(),"pid":std::process::id(),"argv":INSTALL,"invoked_by":null,"started":"2026-11-18T10:00:00Z","ended":"2026-11-18T10:01:00Z","exit_code":0,"documents":[],"error":null})
    }
    fn pending(&self, state: &str) -> Value {
        let mut r = self.row();
        r["state"] = json!(state);
        r["ended"] = Value::Null;
        r["exit_code"] = Value::Null;
        r
    }
    fn plant(&self, r: &Value) -> Vec<u8> {
        let b = serde_json::to_vec_pretty(r).unwrap();
        fs::write(self.path(), &b).unwrap();
        b
    }
    fn unchanged(&self, b: &[u8]) {
        assert_eq!(fs::read(self.path()).unwrap(), b);
        assert!(!self.effect().exists());
    }
}
fn refused(out: &Output, code: &str) {
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(out.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        code
    );
}

#[test]
fn terminal_replay_preserves_history_and_never_reinstalls() {
    let f = Fixture::new();
    assert!(f.run(INSTALL).status.success());
    fs::remove_file(f.effect()).unwrap();
    let original = fs::read(f.path()).unwrap();
    assert!(f.run(INSTALL).status.success());
    f.unchanged(&original);
    for (state, code) in [("finished", 0), ("failed", 17), ("stopped", 130)] {
        let mut r = f.row();
        r["state"] = json!(state);
        r["exit_code"] = json!(code);
        r["documents"] = json!([{"sample":1},null,{"sample":2}]);
        if code != 0 {
            r["error"] = json!({"past":state});
        }
        let b = f.plant(&r);
        let out = f.run(INSTALL);
        assert_eq!(out.status.code(), Some(code));
        let docs: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
            .into_iter()
            .map(Result::unwrap)
            .collect();
        assert_eq!(json!(docs), r["documents"]);
        if code == 0 {
            assert!(out.stderr.is_empty());
        } else {
            assert_eq!(
                serde_json::from_slice::<Value>(&out.stderr).unwrap(),
                r["error"]
            );
        }
        f.unchanged(&b);
    }
}

#[test]
fn changed_arguments_conflict() {
    let f = Fixture::new();
    let b = f.plant(&f.row());
    let mut args = INSTALL.to_vec();
    args.push("--offline");
    refused(&f.run(&args), "operation_id_conflict");
    f.unchanged(&b);
}

#[test]
fn cwd_machine_and_home_are_not_interchangeable() {
    let f = Fixture::new();
    let b = f.plant(&f.row());
    let other = tempfile::tempdir().unwrap();
    refused(
        &f.cmd(INSTALL).current_dir(other.path()).output().unwrap(),
        "operation_id_conflict",
    );
    f.unchanged(&b);
    let mut r = f.row();
    r["machine"] = json!("other-machine");
    let b = f.plant(&r);
    refused(&f.run(INSTALL), "operation_id_conflict");
    f.unchanged(&b);
    r["home"] = json!(other.path());
    let b = f.plant(&r);
    refused(&f.run(INSTALL), "operation_record_unreadable");
    f.unchanged(&b);
}

#[test]
fn masked_arguments_are_never_identity_evidence() {
    let f = Fixture::new();
    for (old, new) in [
        (
            vec!["--set", "token=***"],
            vec!["--set", "token=first-secret"],
        ),
        (
            vec!["--set", "token=***"],
            vec!["--set", "token=other-secret"],
        ),
        (vec!["--set=token=***"], vec!["--set=token=first-secret"]),
    ] {
        let base = [
            "--json",
            "--operation-id",
            "history",
            "app",
            "resume",
            "org.example/demo@1.0.0",
            "-g",
            "--operation",
            "missing",
        ];
        let mut r = f.row();
        r["argv"] = json!([base.as_slice(), &old].concat());
        let b = f.plant(&r);
        let out = f.run(&[base.as_slice(), &new].concat());
        refused(&out, "operation_identity_unverifiable");
        assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
        f.unchanged(&b);
    }
    let mut r = f.row();
    let marker = "https://***@example.invalid/";
    let plain = "https://caller:private-value@example.invalid/";
    r["argv"] = json!([INSTALL, &["--invoked-by", marker]].concat());
    let b = f.plant(&r);
    for args in [
        [INSTALL, &["--invoked-by", plain]].concat(),
        INSTALL.to_vec(),
    ] {
        let out = f.run(&args);
        refused(&out, "operation_identity_unverifiable");
        assert!(!String::from_utf8_lossy(&out.stderr).contains("private-value"));
        f.unchanged(&b);
    }
    let show = f.run(&["--json", "ops", "show", "history"]);
    assert!(show.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&show.stdout).unwrap(), r);
}

#[test]
fn live_running_history_refuses() {
    let f = Fixture::new();
    let b = f.plant(&f.pending("running"));
    refused(&f.run(INSTALL), "operation_running");
    f.unchanged(&b);
}

#[test]
fn lost_or_dead_history_never_replaces_partial_effects() {
    let f = Fixture::new();
    let mut child = f.cmd(&["--version"]).stdout(Stdio::null()).spawn().unwrap();
    let pid = child.id();
    assert!(child.wait().unwrap().success());
    let partial = f.project.path().join("partial");
    fs::write(&partial, b"effect happened once").unwrap();
    for state in ["running", "lost"] {
        let mut r = f.pending(state);
        r["pid"] = json!(pid);
        let b = f.plant(&r);
        refused(&f.run(INSTALL), "operation_outcome_unknown");
        assert_eq!(fs::read(&partial).unwrap(), b"effect happened once");
        f.unchanged(&b);
    }
}

#[test]
fn unreadable_history_is_never_an_absent_id() {
    let f = Fixture::new();
    fs::write(f.path(), b"invalid").unwrap();
    refused(&f.run(INSTALL), "operation_record_unreadable");
    f.unchanged(b"invalid");
    for (k, v) in [
        ("protocol", json!("other")),
        ("id", json!("other")),
        ("home", json!("other")),
        ("exit_code", json!(255)),
        ("exit_code", Value::Null),
        ("ended", json!("invalid")),
        ("started", json!("invalid")),
    ] {
        let mut r = f.row();
        r[k] = v;
        let b = f.plant(&r);
        refused(&f.run(INSTALL), "operation_record_unreadable");
        f.unchanged(&b);
    }
}

#[test]
fn contending_invocations_share_no_second_effect() {
    let f = Fixture::new();
    let home = vibe_safefs::Project::open(&f.user.settings.canonicalize().unwrap()).unwrap();
    let guard = home.try_lock("operation-history.lock").unwrap().unwrap();
    let blocked = f
        .cmd(INSTALL)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = blocked.id();
    assert!(pid > 0);
    refused(&blocked.wait_with_output().unwrap(), "operation_running");
    assert!(!f.path().exists() && !f.effect().exists());
    drop(guard);
    let spawn = || {
        f.cmd(INSTALL)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let a = spawn();
    let b = spawn();
    let ids = [a.id(), b.id()];
    let results = [a.wait_with_output().unwrap(), b.wait_with_output().unwrap()];
    let bytes = fs::read(f.path()).unwrap();
    let row: Value = serde_json::from_slice(&bytes).unwrap();
    let owner = ids.iter().position(|p| json!(p) == row["pid"]).unwrap();
    assert!(results[owner].status.success());
    let other = &results[1 - owner];
    if !other.status.success() {
        refused(other, "operation_running");
    }
    assert!(f.effect().is_file());
    fs::remove_file(f.effect()).unwrap();
    assert!(f.run(INSTALL).status.success());
    f.unchanged(&bytes);
}

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_test_support::UserScratch;
use vibe_wire::generated::operation_record::{OperationRecord, State};

// Exercise the shared sink directly with nested values not emitted by an
// ordinary command. The command-level cases below use the actual binary.
#[path = "../src/output/sink.rs"]
mod sink;

struct Fixture {
    user: UserScratch,
    project: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        user.init_project(project.path());
        fs::create_dir_all(&user.settings).unwrap();
        Self { user, project }
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.current_dir(self.project.path())
            .env("VIBE_SETTINGS", &self.user.settings)
            .env(vibe_test_support::REGISTRY_CACHE_ENV, &self.user.cache)
            .env(vibe_test_support::SEARCH_CACHE_ENV, &self.user.search_cache)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBEVM_HOME")
            .env_remove("VIBEVM_INSTALL_ROOT")
            .env_remove("VIBE_INVOKED_BY")
            .env_remove("VIBE_PROGRESS_FORMAT")
            .stdin(Stdio::null());
        cmd
    }
    fn install(&self, id: &str) -> Command {
        let mut cmd = self.cmd();
        cmd.args([
            "--json",
            "--operation-id",
            id,
            "--progress-format",
            "json",
            "install",
            "--path",
        ])
        .arg(self.project.path())
        .arg("--assume-yes");
        cmd
    }
    fn path(&self, id: &str) -> PathBuf {
        self.user
            .settings
            .join("operations")
            .join(format!("{id}.json"))
    }
    fn record(&self, id: &str) -> OperationRecord {
        serde_json::from_slice(&fs::read(self.path(id)).unwrap()).unwrap()
    }
    fn untouched(&self) {
        assert!(!self.project.path().join(".vibe/lifecycle.toml").exists());
    }
}

#[test]
fn closed_pipes_preserve_the_scoped_terminal_record() {
    let f = Fixture::new();
    let mut child = f
        .install("first")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    drop(child.stderr.take());
    assert!(child.wait().unwrap().success());
    let record = f.record("first");
    assert_eq!(record.protocol, "vibe-operation/1");
    assert_eq!(record.id, "first");
    assert_eq!(record.state, State::Finished);
    assert_eq!(record.pid, child.id());
    assert_eq!(
        record.machine,
        vibe_lifecycle::LeaseHolder::current().machine
    );
    assert_eq!(
        Path::new(&record.home),
        f.user.settings.canonicalize().unwrap()
    );
    assert_eq!(
        Path::new(&record.cwd),
        f.project.path().canonicalize().unwrap()
    );
    assert!(!record.started.is_empty());
    assert!(record.ended.is_some());
    assert_eq!(record.exit_code, Some(0));
    assert!(!record.documents.is_empty());
    assert!(record.error.is_none());
    assert!(f.project.path().join(".vibe/lifecycle.toml").is_file());
}

#[test]
fn recording_requires_json_before_work() {
    let f = Fixture::new();
    let out = f
        .cmd()
        .args(["--operation-id", "first", "install", "--assume-yes"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!f.path("first").parent().unwrap().exists());
    f.untouched();
}

#[test]
fn resume_uses_its_own_operation_and_scrubs_parameters() {
    let f = Fixture::new();
    let out = f
        .cmd()
        .args([
            "--json",
            "--operation-id",
            "history",
            "--invoked-by",
            "caller-hunter2",
            "app",
            "resume",
            "org.example/demo@1.0.0",
            "-g",
            "--operation",
            "not-parked",
            "--set",
            "token=hunter2",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let record = f.record("history");
    assert_eq!(record.state, State::Failed);
    assert_eq!(record.exit_code, Some(2));
    assert_eq!(record.error.unwrap()["code"], "resume_mismatch");
    assert_eq!(record.invoked_by.as_deref(), Some("caller-***"));
    assert!(
        record
            .argv
            .windows(2)
            .any(|p| p == ["--operation", "not-parked"])
    );
    assert!(record.argv.windows(2).any(|p| p == ["--set", "token=***"]));
    assert!(
        !fs::read_to_string(f.path("history"))
            .unwrap()
            .contains("hunter2")
    );
}

#[test]
fn duplicate_id_never_overwrites_or_runs() {
    let f = Fixture::new();
    let path = f.path("reserved");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"pre-existing history\n").unwrap();
    let out = f.install("reserved").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("operation_record_unreadable"));
    assert_eq!(fs::read(path).unwrap(), b"pre-existing history\n");
    f.untouched();
}

#[test]
fn concurrent_id_is_exclusive_before_any_work() {
    let f = Fixture::new();
    let home = vibe_safefs::Project::open(&f.user.settings.canonicalize().unwrap()).unwrap();
    let guard = home.try_lock("operation-held.lock").unwrap().unwrap();
    let out = f.install("held").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("operation_running"));
    assert!(!f.path("held").exists());
    f.untouched();
    drop(guard);
    assert!(f.install("held").output().unwrap().status.success());
    let bytes = fs::read(f.path("held")).unwrap();
    fs::remove_file(f.project.path().join(".vibe/lifecycle.toml")).unwrap();
    assert_eq!(f.install("held").output().unwrap().status.code(), Some(0));
    f.untouched();
    assert_eq!(fs::read(f.path("held")).unwrap(), bytes);
}

#[test]
fn capture_scrubs_nested_keys_values_and_error_without_changing_live_json() {
    let (scrubber, argv) = sink::Scrubber::argv(
        [
            "https://name:password@foo.invalid",
            "--set",
            "a=first-secret",
            "--set=b=other-secret",
        ]
        .map(str::to_owned)
        .into_iter(),
    );
    sink::start_capture(scrubber);
    let nested =
        r#"{"first-secret":[{"other-secret":"https://name:password@foo.invalid first-secret"}]}"#;
    sink::document(nested);
    sink::envelope(nested);
    let c = sink::take_capture();
    let expected = serde_json::json!({"***":[{"***":"https://***@foo.invalid ***"}]});
    assert_eq!(c.documents, [Some(expected.clone())]);
    assert_eq!(c.error, Some(expected));
    let bytes = serde_json::to_string(&(argv, c.documents, c.error)).unwrap();
    for secret in ["first-secret", "other-secret", "name:password"] {
        assert!(!bytes.contains(secret));
    }
    let (scrubber, _) = sink::Scrubber::argv(["--set=a=x".into()].into_iter());
    sink::start_capture(scrubber);
    sink::document(nested);
    sink::envelope(nested);
    let c = sink::take_capture();
    assert!(c.documents.is_empty() && c.error.is_none());
}

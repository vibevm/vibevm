//! End-to-end CLI, evaluator isolation, and mixed-transport revision checks.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};
struct Fixture {
    _dir: tempfile::TempDir,
    bin: PathBuf,
    db: PathBuf,
    run: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let mut b = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            b.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = b.tempdir().unwrap();
        let p = dir.path();
        let bin = p.join(if cfg!(windows) {
            "jsonslug.exe"
        } else {
            "jsonslug"
        });
        #[cfg(unix)]
        assert!(
            Command::new("install")
                .args(["-m", "700", env!("CARGO_BIN_EXE_jsonslug")])
                .arg(&bin)
                .status()
                .unwrap()
                .success()
        );
        #[cfg(not(unix))]
        fs::copy(env!("CARGO_BIN_EXE_jsonslug"), &bin).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self {
            run: p.join("run"),
            db: p.join("data/store.db"),
            bin,
            _dir: dir,
        }
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(&self.bin);
        c.arg("--db")
            .arg(&self.db)
            .arg("--runtime-dir")
            .arg(&self.run)
            .args(["--idle-exit-secs", "20"]);
        c
    }
    fn ok(&self, args: &[&str]) -> Value {
        value(self.cmd().args(args).output().unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.cmd().args(["daemon", "stop"]).output();
    }
}
fn value(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn jsl3_cli_roundtrip() {
    let f = Fixture::new();
    let out = f.cmd().arg("--version").output().unwrap();
    assert_eq!(
        out.stdout,
        concat!("jsonslug ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    assert!(!f.run.exists());
    let source = f._dir.path().join("seed.json");
    fs::write(&source, br#"{"tasks":{"a":{"title":"hello"}}}"#).unwrap();
    f.ok(&[
        "import",
        source.to_str().unwrap(),
        "--collection",
        "tasks",
        "--fts",
        "title",
    ]);
    assert_eq!(
        f.ok(&["search", "tasks", "hello"]),
        json!({"title":"hello"})
    );
    assert_eq!(f.ok(&["set", ".count", "1"])["revision"], 2);
    assert_eq!(f.ok(&["get", ".count"]), 1);
    assert_eq!(f.ok(&["query", ".tasks | length"]), 1);
    f.ok(&["eval", "--write", ".count += 1"]);
    assert_eq!(f.ok(&["get", ".count"]), 2);
    f.ok(&["patch", ".", "{\"x\":true}"]);
    f.ok(&["del", ".x"]);
    f.ok(&["flush"]);
    let shadow: Value =
        serde_json::from_slice(&fs::read(f.db.with_extension("json")).unwrap()).unwrap();
    assert_eq!(shadow["count"], 2);
    assert!(f.ok(&["daemon", "status"])["pid"].is_number());
    f.ok(&["daemon", "stop"]);
}
#[test]
fn jsl3_direct_and_daemon_cas() {
    let f = Fixture::new();
    f.ok(&["--direct", "set", ".x", "0"]);
    assert!(!f.run.exists());
    f.ok(&["daemon", "start"]);
    let barrier = std::sync::Barrier::new(2);
    let outs = std::thread::scope(|s| {
        let a = s.spawn(|| {
            barrier.wait();
            f.cmd()
                .args(["--direct", "--expected", "1", "set", ".x", "1"])
                .output()
                .unwrap()
        });
        barrier.wait();
        let b = f
            .cmd()
            .args(["--expected", "1", "set", ".x", "2"])
            .output()
            .unwrap();
        [a.join().unwrap(), b]
    });
    assert_eq!(outs.iter().filter(|o| o.status.success()).count(), 1);
    assert!(
        outs.iter()
            .any(|o| String::from_utf8_lossy(&o.stderr).contains("revision conflict"))
    );
    assert_eq!(f.ok(&["status"])["revision"], 2);
}
#[cfg(target_os = "linux")]
fn eval_children(pid: u64) -> Vec<PathBuf> {
    let mut children = vec![];
    for task in fs::read_dir(format!("/proc/{pid}/task")).unwrap().flatten() {
        for id in fs::read_to_string(task.path().join("children"))
            .unwrap_or_default()
            .split_whitespace()
        {
            children.push(Path::new("/proc").join(id))
        }
    }
    children
}
#[test]
fn jsl3_eval_limits_evict_active_and_reap() {
    let f = Fixture::new();
    let pid = f.ok(&["daemon", "start"])["pid"].as_u64().unwrap();
    let start = Instant::now();
    let mut busy = f
        .cmd()
        .args(["eval", "0 | until(false; . + 1)"])
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    #[cfg(target_os = "linux")]
    let children = loop {
        let c = eval_children(pid);
        if !c.is_empty() {
            break c;
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::sleep(Duration::from_millis(5));
    };
    let other = f._dir.path().join("other/db");
    let out = Command::new(&f.bin)
        .arg("--runtime-dir")
        .arg(&f.run)
        .arg("--db")
        .arg(other)
        .arg("status")
        .output()
        .unwrap();
    assert_eq!(value(out)["revision"], 0);
    let evict = f.cmd().args(["daemon", "evict"]).spawn().unwrap();
    assert!(!busy.wait().unwrap().success());
    assert!(evict.wait_with_output().unwrap().status.success());
    assert!(start.elapsed() < Duration::from_secs(8));
    #[cfg(target_os = "linux")]
    assert!(children.iter().all(|p| !p.exists()));
    fs::remove_dir_all(f.db.parent().unwrap()).unwrap();
    let start = Instant::now();
    assert!(
        !f.cmd()
            .args(["eval", "repeat(1)"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(start.elapsed() < Duration::from_secs(6));
    #[cfg(target_os = "linux")]
    assert!(eval_children(pid).is_empty());
    assert_eq!(f.ok(&["daemon", "status"])["pid"], pid);
}

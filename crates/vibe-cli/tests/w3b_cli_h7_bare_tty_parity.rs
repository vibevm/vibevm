#![deny(unsafe_code)]
#![cfg(unix)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Output},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use vibe_wt::lease::inspect_worktree_lease_readonly;
struct ChildGuard {
    child: Option<Child>,
    release_file: PathBuf,
}
impl ChildGuard {
    fn disarm(&mut self) -> Child {
        self.child.take().unwrap()
    }
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = fs::write(&self.release_file, "1");
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn wait_until(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < deadline, "timeout waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}
struct Barrier {
    ready: PathBuf,
    release: PathBuf,
    exited: PathBuf,
}
impl Barrier {
    fn new(f: &Fixture, n: u8) -> Self {
        Self {
            ready: f.markers_dir.join(format!("ready_{n}")),
            release: f.markers_dir.join(format!("release_{n}")),
            exited: f.markers_dir.join(format!("exited_{n}")),
        }
    }
    fn spawn(&self, f: &Fixture, args: &[&str]) -> ChildGuard {
        let child = f
            .command()
            .args(["agent", "holder"])
            .args(args)
            .env("VIBE_TEST_READY", &self.ready)
            .env("VIBE_TEST_RELEASE", &self.release)
            .env("VIBE_TEST_EXITED", &self.exited)
            .spawn()
            .unwrap();
        let guard = ChildGuard {
            child: Some(child),
            release_file: self.release.clone(),
        };
        wait_until("holder ready", || self.ready.exists());
        guard
    }
    fn release(&self) {
        fs::write(&self.release, "1").unwrap();
        wait_until("launcher exit", || self.exited.exists());
    }
    fn finish(&self, mut guard: ChildGuard) {
        self.release();
        assert!(guard.disarm().wait().unwrap().success());
    }
}

fn ok(out: Output) {
    assert!(out.status.success(), "{out:?}");
}
fn git(root: &Path, args: &[&str]) {
    ok(Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap());
}
struct Fixture {
    home: TempDir,
    root: PathBuf,
    common: PathBuf,
    markers_dir: PathBuf,
    xdg_dir: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let base = home.path().canonicalize().unwrap();
        let root = base.join("repo");
        let specs = base.join("specs");
        let common = root.join(".git");
        let markers_dir = home.path().join("markers");
        let xdg_dir = base.join("xdg");
        fs::create_dir(&markers_dir).unwrap();
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "Fixture"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        git(&root, &["commit", "--allow-empty", "-qm", "base"]);
        let f = Self {
            home,
            root,
            common,
            markers_dir,
            xdg_dir,
        };
        ok(f.command()
            .args([
                "init",
                "--stealth",
                "--source-dir",
                f.root.to_str().unwrap(),
                "--vibe-dir",
                specs.to_str().unwrap(),
                "--stealth-alias",
                "svc",
                "--group",
                "org.demo",
                "--name",
                "svc",
            ])
            .output()
            .unwrap());
        fs::write(
            f.home.path().join("settings/agents.toml"),
            r#"
[launchers.breaker]
kind='claude'
command=['sh','-c','''
pwd > "$VIBE_TEST_PATH"
printf 'gitdir: /nonexistent-broken-gitdir\n' > .git
exit 0
''','breaker']
[launchers.holder]
kind='claude'
command=['sh','-c','''
printf ready > "$VIBE_TEST_READY"
i=0
while [ ! -f "$VIBE_TEST_RELEASE" ] && [ "$i" -lt 200 ]; do
    sleep 0.05
    i=$((i+1))
done
printf exited > "$VIBE_TEST_EXITED"
exit 0
''','holder']
[launchers.second]
kind='claude'
command=['sh','-c','printf launched > "$VIBE_TEST_SENTINEL"; exit 0','second']
"#,
        )
        .unwrap();
        f
    }
    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        c.current_dir(&self.root)
            .env("HOME", self.home.path())
            .env("VIBE_SETTINGS", self.home.path().join("settings"))
            .env("XDG_CONFIG_HOME", &self.xdg_dir)
            .env("VWT_CONFIG_PATH", self.home.path().join("absent"));
        c.stdin(std::process::Stdio::null());
        c
    }
    fn link(&self, name: &str) -> PathBuf {
        let p = self.home.path().join(name);
        git(
            &self.root,
            &["worktree", "add", "-qb", name, p.to_str().unwrap()],
        );
        p
    }
    fn second(&self, args: &[&str], sentinel: &Path) -> Output {
        self.command()
            .args(["agent", "second"])
            .args(args)
            .env("VIBE_TEST_SENTINEL", sentinel)
            .output()
            .unwrap()
    }
}

fn diagnostic(out: Output) -> String {
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.status.success()
            && msg.contains("Why:")
            && msg.contains("Fix:")
            && !msg.contains("spec://"),
        "{msg}"
    );
    msg
}
#[test]
fn vibe_wt_vibe_agent_and_worktree_exit_strip_spec_uris_and_render_what_why_fix() {
    let f = Fixture::new();
    for args in [
        vec!["wt", "remove", "missing-wt"],
        vec!["--json", "wt", "remove", "missing-wt"],
        vec!["wt", "remove", "."],
    ] {
        let msg = diagnostic(f.command().args(&args).output().unwrap());
        assert!(
            msg.contains(if args.last() == Some(&".") {
                "main-worktree"
            } else {
                "missing-wt"
            }),
            "{msg}"
        );
    }
    let feat = f.link("feat");
    let barrier = Barrier::new(&f, 1);
    let guard = barrier.spawn(&f, &["+wt=feat"]);
    let (lease, live) = inspect_worktree_lease_readonly(&f.common, &feat)
        .unwrap()
        .unwrap();
    assert!(live);
    let marker = f.markers_dir.join("second");
    let msg = diagnostic(f.second(&["+wt=feat"], &marker));
    assert!(
        msg.contains("holder")
            && msg.contains("UTC")
            && !msg.contains(&lease.acquired_at_epoch_secs.to_string())
            && !marker.exists(),
        "{msg}"
    );
    barrier.finish(guard);
    let f = Fixture::new();
    let record = f.markers_dir.join("broken");
    let out = f
        .command()
        .args(["agent", "breaker", "+wt=feat/exit-break", "+remove"])
        .env("VIBE_TEST_PATH", &record)
        .output()
        .unwrap();
    let msg = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{msg}");
    assert!(
        msg.contains("Worktree retained:")
            && msg.contains("Why:")
            && msg.contains("Fix:")
            && !msg.contains("spec://"),
        "{msg}"
    );
    let path = PathBuf::from(fs::read_to_string(record).unwrap().trim());
    assert_ne!(path, f.root);
    assert_eq!(
        fs::read_to_string(path.join(".git")).unwrap(),
        "gitdir: /nonexistent-broken-gitdir\n"
    );
}

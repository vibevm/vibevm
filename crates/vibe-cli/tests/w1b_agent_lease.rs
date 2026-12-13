//! Cooperative launcher exclusion across real linked Git worktrees.
#![cfg(unix)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use std::{
    process::Child,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use vibe_wt::config::{ApprovalsStore, WtConfigLayer};
use vibe_wt::lease::{AgentLeaseRecord, acquire_agent_lease, inspect_worktree_lease_readonly};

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
fn refused(out: Output, sentinel: &Path, holder: &str) {
    assert!(
        !out.status.success(),
        "success={}, sentinel exists={}",
        out.status.success(),
        sentinel.exists()
    );
    assert!(!sentinel.exists());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(holder), "{stderr}");
    assert!(stderr.contains("vibe agent second +child"), "{stderr}");
}

#[test]
fn second_concurrent_agent_on_same_worktree_refuses_before_launch_and_names_holder_and_child_remedy()
 {
    let dry = Fixture::new();
    let dry_wt = dry.link("dry_feat");
    let logs = dry.common.join("vwt/logs");
    assert!(!logs.exists());
    let dry_held =
        acquire_agent_lease(&dry.common, &dry_wt, Some("dry_feat"), "dry-holder").unwrap();
    let dry_marker = dry.markers_dir.join("sentinel_1");
    refused(
        dry.second(&["+wt=dry_feat", "--dry-run"], &dry_marker),
        &dry_marker,
        "dry-holder",
    );
    assert!(!logs.exists());
    drop(dry_held);

    let f = Fixture::new();
    let wt_feat = f.link("feat");
    let sentinel = f.markers_dir.join("sentinel_1");
    let held = acquire_agent_lease(&f.common, &wt_feat, Some("feat"), "holder-claude").unwrap();
    refused(
        f.second(&["+wt=feat"], &sentinel),
        &sentinel,
        "holder-claude",
    );
    refused(
        f.second(&["--worktree", "feat"], &sentinel),
        &sentinel,
        "holder-claude",
    );
    drop(held);

    let barrier = Barrier::new(&f, 1);
    let guard = barrier.spawn(&f, &["+wt=feat"]);
    refused(f.second(&["+wt=feat"], &sentinel), &sentinel, "holder");
    barrier.finish(guard);
}

fn records(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect()
}

#[test]
fn agent_exit_releases_lease_before_plus_remove_and_sigkill_crash_auto_reaps_on_next_launch() {
    let f = Fixture::new();
    let leases_dir = f.common.join("vwt/leases");
    let hook_obs_2 = f.markers_dir.join("hook_obs_2");
    assert!(!leases_dir.to_string_lossy().contains('\''));
    assert!(!hook_obs_2.to_string_lossy().contains('\''));
    let hook_cmd = format!(
        "sh -c 'ls \"$1\"/*.json >/dev/null 2>&1 && printf LEASE_PRESENT > \"$2\" || printf LEASE_ABSENT > \"$2\"' sh '{}' '{}'",
        leases_dir.display(),
        hook_obs_2.display()
    );
    let mut layer = WtConfigLayer::default();
    layer.hooks.pre_remove.push(hook_cmd.clone());
    fs::write(f.root.join(".vwt.toml"), toml::to_string(&layer).unwrap()).unwrap();
    git(&f.root, &["add", ".vwt.toml"]);
    git(&f.root, &["commit", "-qm", "observe lease at removal"]);
    let mut store = ApprovalsStore::default();
    store
        .approve(&f.common.to_string_lossy(), &hook_cmd)
        .unwrap();
    store.save(&f.xdg_dir.join("vwt/approvals.toml")).unwrap();

    fs::create_dir_all(&leases_dir).unwrap();
    assert!(records(&leases_dir).is_empty());
    let barrier = Barrier::new(&f, 2);
    let guard = barrier.spawn(&f, &["+child=ephemeral", "+remove"]);
    let files = records(&leases_dir);
    assert_eq!(files.len(), 1);
    let rec = serde_json::from_slice::<AgentLeaseRecord>(&fs::read(&files[0]).unwrap()).unwrap();
    assert_eq!(rec.agent, "holder");
    assert_eq!(rec.branch.as_deref(), Some("ephemeral"));
    let ephemeral_path = rec.worktree_path.clone();
    assert!(ephemeral_path.exists());
    barrier.finish(guard);
    assert!(!ephemeral_path.exists());
    assert_eq!(fs::read_to_string(&hook_obs_2).unwrap(), "LEASE_ABSENT");

    let wt_crashable = f.link("crashable");
    let crash = Barrier::new(&f, 3);
    let mut guard = crash.spawn(&f, &["+wt=crashable"]);
    let mut wrapper_child = guard.disarm();
    wrapper_child.kill().unwrap();
    let _ = wrapper_child.wait().unwrap();
    crash.release();
    wait_until("stale holder record", || {
        matches!(
            inspect_worktree_lease_readonly(&f.common, &wt_crashable),
            Ok(Some((rec, false))) if rec.agent == "holder"
        )
    });
    let sentinel = f.markers_dir.join("sentinel_3");
    ok(f.second(&["+wt=crashable"], &sentinel));
    assert!(sentinel.exists());
    assert!(records(&leases_dir).is_empty());
}

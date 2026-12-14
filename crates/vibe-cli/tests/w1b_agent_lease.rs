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

#[test]
fn orchestrator_vibe_agent_forwards_lease_owners_and_merges_finished_children_into_leased_parent() {
    fn wait_until_timeout(what: &str, timeout: Duration, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + timeout;
        while !check() {
            assert!(Instant::now() < deadline, "timeout waiting for {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }
    let f = Fixture::new();
    let clean_vibe = || {
        let mut c = f.command();
        c.env_remove("VWT_LEASE_OWNERS")
            .env_remove("ORCA_TERMINAL_HANDLE");
        c
    };
    let orch_wt = f.link("orch-parent");
    let orch = f.home.path().join("orch.sh");
    let sub = f.home.path().join("sub_commit.sh");
    fs::write(
        &sub,
        r#"set -eu
printf '%s\n' "${VWT_LEASE_OWNERS:-}" >> "$VIBE_SUB_PROOFS"
[ -n "$VIBE_RECORD_PATH" ]
pwd -P > "$VIBE_RECORD_PATH"
printf 'payload\n' > "$VIBE_SUB_FILE"
git add "$VIBE_SUB_FILE"
git commit -qm "add $VIBE_SUB_FILE"
exit 0
"#,
    )
    .unwrap();
    fs::write(&orch, r#"set -eu
printf '%s' "${VWT_LEASE_OWNERS:-}" > "$VIBE_ORCH_PROOF"
printf ready > "$VIBE_TEST_READY"
i=0
while [ ! -f "$VIBE_ORCH_GO" ] && [ ! -f "$VIBE_TEST_RELEASE" ] && [ "$i" -lt 200 ]; do
    sleep 0.05; i=$((i+1))
done
if [ -f "$VIBE_TEST_RELEASE" ]; then exit 0; fi
[ -f "$VIBE_ORCH_GO" ]
VIBE_RECORD_PATH="$VIBE_SUB1_PATH" VIBE_SUB_FILE=sub1.txt "$VIBE_BIN" agent sub_commit +child=sub-1 +merge --no-prefix
VIBE_RECORD_PATH="$VIBE_SUB2_PATH" VIBE_SUB_FILE=sub2.txt "$VIBE_BIN" agent sub_commit +child=sub-2 +keep --no-prefix
(cd "$(cat "$VIBE_SUB2_PATH")" && "$VIBE_BIN" wt merge --target orch-parent)
if [ "$(uname -s)" = Linux ]; then
    VIBE_RECORD_PATH="$VIBE_SUB3_PATH" VIBE_SUB_FILE=sub3.txt "$VIBE_BIN" agent sub_commit +child=sub-3 +keep --no-prefix
    (cd "$(cat "$VIBE_SUB3_PATH")" && env -u VWT_LEASE_OWNERS "$VIBE_BIN" wt merge --target orch-parent)
fi
printf ok > "$VIBE_ORCH_DONE"
i=0
while [ ! -f "$VIBE_TEST_RELEASE" ] && [ "$i" -lt 200 ]; do
    sleep 0.05; i=$((i+1))
done
[ -f "$VIBE_TEST_RELEASE" ]
printf exited > "$VIBE_TEST_EXITED"
exit 0
"#).unwrap();
    let launcher = |name: &str, path: &Path| {
        format!(
            "[launchers.{name}]\nkind='claude'\ncommand=['sh','{}']\n",
            path.display()
        )
    };
    let config = launcher("orch", &orch) + &launcher("sub_commit", &sub);
    fs::write(f.home.path().join("settings/agents.toml"), config).unwrap();
    let barrier = Barrier::new(&f, 4);
    let proof = f.markers_dir.join("proof");
    let go = f.markers_dir.join("go");
    let done = f.markers_dir.join("done");
    let proofs = f.markers_dir.join("sub_proofs");
    let paths = ["sub1", "sub2", "sub3"].map(|name| f.markers_dir.join(name));
    let child = clean_vibe()
        .args(["agent", "orch", "+wt=orch-parent", "--no-prefix"])
        .env("VIBE_BIN", env!("CARGO_BIN_EXE_vibe"))
        .env("VIBE_ORCH_PROOF", &proof)
        .env("VIBE_TEST_READY", &barrier.ready)
        .env("VIBE_ORCH_GO", &go)
        .env("VIBE_ORCH_DONE", &done)
        .env("VIBE_TEST_RELEASE", &barrier.release)
        .env("VIBE_TEST_EXITED", &barrier.exited)
        .env("VIBE_SUB_PROOFS", &proofs)
        .env("VIBE_SUB1_PATH", &paths[0])
        .env("VIBE_SUB2_PATH", &paths[1])
        .env("VIBE_SUB3_PATH", &paths[2])
        .spawn()
        .unwrap();
    let mut guard = ChildGuard {
        child: Some(child),
        release_file: barrier.release.clone(),
    };
    let timeout = Duration::from_secs(15);
    wait_until_timeout("orch ready", timeout, || barrier.ready.exists());
    let orch_proof = fs::read_to_string(proof).unwrap();
    assert!(!orch_proof.is_empty(), "missing orchestrator lease proof");
    let Some((scope_hex, secret_hex)) = orch_proof.split_once(':') else {
        panic!("invalid proof")
    };
    assert!(scope_hex.len() == 16 && secret_hex.len() == 32);
    let leases = f.common.join("vwt/leases");
    let files = records(&leases);
    assert_eq!(files.len(), 1);
    let raw = fs::read_to_string(&files[0]).unwrap();
    let rec: AgentLeaseRecord = serde_json::from_str(&raw).unwrap();
    assert_eq!(rec.worktree_path, orch_wt.canonicalize().unwrap());
    assert!(rec.owner_proof_sha256.is_some());
    #[cfg(target_os = "linux")]
    assert!(rec.ancestry_ticks.is_some() && rec.boot_id.is_some() && rec.pid_ns_id.is_some());
    assert!(!raw.contains(&orch_proof) && !raw.contains(secret_hex));

    let external = |branch: &str, file: &str| {
        let dir = f.home.path().join(branch);
        let path = dir.to_str().unwrap();
        git(&orch_wt, &["worktree", "add", "-qb", branch, path]);
        fs::write(dir.join(file), "payload\n").unwrap();
        git(&dir, &["add", file]);
        git(&dir, &["commit", "-qm", file]);
        dir
    };
    let ext_foreign = external("ext-foreign", "foreign.txt");
    let ext_delegated = external("ext-delegated", "delegated.txt");
    let merge = ["wt", "merge", "--target", "orch-parent"];
    let mut foreign = clean_vibe();
    foreign.current_dir(&ext_foreign).args(merge);
    let out = foreign.output().unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("leased by agent"),
        "{out:?}"
    );
    assert!(!orch_wt.join("foreign.txt").exists());
    ok(clean_vibe()
        .current_dir(&ext_delegated)
        .env("VWT_LEASE_OWNERS", &orch_proof)
        .args(merge)
        .output()
        .unwrap());
    assert!(orch_wt.join("delegated.txt").is_file() && !ext_delegated.join(".git").exists());
    let list = Command::new("git")
        .current_dir(&orch_wt)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .unwrap();
    assert!(list.status.success());
    assert!(!String::from_utf8_lossy(&list.stdout).contains("/ext-delegated"));

    fs::write(go, "1").unwrap();
    wait_until_timeout("orch done", timeout, || {
        if let Some(status) = guard.child.as_mut().unwrap().try_wait().unwrap() {
            panic!("orch exited early: {status}; see inherited output");
        }
        fs::read_to_string(&done).is_ok_and(|s| s == "ok")
    });
    assert_eq!(fs::read_to_string(done).unwrap(), "ok");
    let proofs = fs::read_to_string(proofs).unwrap();
    let expected = if cfg!(target_os = "linux") { 3 } else { 2 };
    let mut children = std::collections::HashSet::new();
    assert_eq!(proofs.lines().count(), expected);
    for line in proofs.lines() {
        let (first, second) = line.split_once(',').unwrap();
        assert!(first == orch_proof && !second.is_empty() && second != orch_proof);
        assert!(!second.contains(',') && children.insert(second));
    }
    for (i, path) in paths.iter().take(expected).enumerate() {
        let recorded = fs::read_to_string(path).unwrap();
        let dir = Path::new(recorded.trim_end());
        assert!(dir.is_absolute() && !dir.join(".git").exists());
        assert!(orch_wt.join(format!("sub{}.txt", i + 1)).is_file());
    }
    assert!(matches!(
        inspect_worktree_lease_readonly(&f.common, &orch_wt),
        Ok(Some((_, true)))
    ));
    fs::write(barrier.release, "1").unwrap();
    let mut exit_status = None;
    wait_until_timeout("orch exit", timeout, || {
        exit_status = guard.child.as_mut().unwrap().try_wait().unwrap();
        exit_status.is_some()
    });
    assert!(exit_status.unwrap().success());
    let _ = guard.disarm();
    assert!(records(&leases).is_empty());
}

//! End-to-end fan-out, crash/relaunch and leased-parent integration witnesses.
#![cfg(unix)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};
use vibe_wt::{RepoContext, ops_inspect::AgentFanoutSummary};
fn git(path: &Path, args: &[&str]) -> Output {
    let o = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
    o
}
fn ok(o: Output) -> Output {
    assert!(o.status.success(), "{o:?}");
    o
}
struct F {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
    settings: PathBuf,
}
impl F {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let root = home.join("repo");
        let settings = home.join("settings");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&settings).unwrap();
        for a in [
            vec!["init", "-qb", "main"],
            vec!["config", "user.name", "T"],
            vec!["config", "user.email", "t@example.invalid"],
        ] {
            git(&root, &a);
        }
        fs::write(root.join(".gitignore"), "target/\n.env.vwt\n").unwrap();
        let pre = "if [ \"$VWT_BRANCH\" = c-reflock ]; then touch \"$(git rev-parse --path-format=absolute --git-common-dir)/refs/heads/c-reflock.lock\"; fi";
        let post = "if [ \"$VWT_BRANCH\" = c-posterr ]; then exit 1; fi";
        let mut cfg = vibe_wt::config::WtConfigLayer::default();
        cfg.hooks.pre_remove.push(pre.into());
        cfg.hooks.post_remove.push(post.into());
        fs::write(root.join(".vwt.toml"), toml::to_string(&cfg).unwrap()).unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        let mut approvals = vibe_wt::config::ApprovalsStore::default();
        for cmd in [pre, post] {
            approvals
                .approve(&root.join(".git").to_string_lossy(), cmd)
                .unwrap();
        }
        approvals
            .save(&home.join("xdg/vwt/approvals.toml"))
            .unwrap();
        let script = home.join("probe.sh");
        fs::write(&script,r#"set -eu
case "$ACTION" in
cache) mkdir -p target; printf 'Signature: 8a477f597d28d172789f06886806bc55' > target/CACHEDIR.TAG; printf cache > target/output;;
dirty) printf changed > artifact;;
commit) printf committed > commit-file; git add commit-file; git commit -qm result;;
wait) printf retained > interrupted-dirty; touch "$READY"; i=0; while [ ! -f "$RELEASE" ]; do i=$((i+1)); [ $i -lt 1000 ] || exit 1; sleep 0.02; done; touch "$EXITED";;
esac
"#).unwrap();
        fs::write(
            settings.join("agents.toml"),
            format!(
                "[launchers.probe]\nkind='claude'\ncommand=['sh',{}]\n",
                serde_json::to_string(&script).unwrap()
            ),
        )
        .unwrap();
        Self {
            _tmp: tmp,
            home,
            root,
            settings,
        }
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        c.current_dir(&self.root)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join("xdg"))
            .env("VIBE_SETTINGS", &self.settings)
            .env("VWT_CONFIG_PATH", self.home.join("absent"))
            .env_remove("VWT_LEASE_OWNERS")
            .env_remove("ORCA_TERMINAL_HANDLE")
            .stdin(Stdio::null());
        c
    }
    fn launch(&self, name: &str, strategy: Option<&str>, action: &str) -> Output {
        let mut c = self.cmd();
        c.args(["agent", "probe", &format!("+wt={name}")]);
        if let Some(s) = strategy {
            c.arg(s);
        }
        c.arg("--no-prefix").env("ACTION", action).output().unwrap()
    }
    fn path(&self, name: &str) -> PathBuf {
        self.home.join(format!("repo.{name}"))
    }
    fn summary(&self) -> AgentFanoutSummary {
        let o = ok(self
            .cmd()
            .args(["wt", "status", "--json"])
            .output()
            .unwrap());
        let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        serde_json::from_value(json["agent_fanout"].clone()).unwrap()
    }
    fn counts(&self, expected: (usize, usize, usize, usize)) {
        let s = self.summary();
        assert_eq!(
            (s.running, s.changed, s.unchanged_removed, s.interrupted),
            expected,
            "{s:?}"
        );
        let o = ok(self.cmd().args(["wt", "status"]).output().unwrap());
        assert!(
            String::from_utf8_lossy(&o.stdout).contains(&format!(
                "{} running, {} changed, {} unchanged (removed), {} interrupted",
                expected.0, expected.1, expected.2, expected.3
            )),
            "{o:?}"
        );
    }
    fn held(&self, n: u8) -> Held {
        let ready = self.home.join(format!("ready{n}"));
        let release = self.home.join(format!("release{n}"));
        let exited = self.home.join(format!("exited{n}"));
        let child = self
            .cmd()
            .args(["agent", "probe", "+wt=c-killed", "+keep", "--no-prefix"])
            .env("ACTION", "wait")
            .env("READY", &ready)
            .env("RELEASE", &release)
            .env("EXITED", &exited)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let h = Held {
            child,
            release,
            exited,
        };
        wait(|| ready.exists());
        h
    }
}
fn wait(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !predicate() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}
struct Held {
    child: Child,
    release: PathBuf,
    exited: PathBuf,
}
impl Drop for Held {
    fn drop(&mut self) {
        let _ = fs::write(&self.release, "");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

use vibe_wt::family::*;
fn verify(f: &F, secret: bool) {
    let r = RepoContext::discover(&f.root).unwrap();
    let mut e = vibe_wt::WtEnv::empty();
    e.home = Some(f.home.clone());
    e.xdg_config_home = Some(f.home.join("xdg"));
    e.config_path = Some(f.home.join("absent"));
    e.offline = true;
    let d = FamilyStore::new(&r.git_common_dir).read().unwrap();
    let places = d
        .places
        .values()
        .map(|p| {
            let root = Path::new(&p.path);
            ExpectedPlaceState {
                place_id: p.id.clone(),
                expected_index: Some(capture_index_oracle(&r, root).unwrap()),
                expected_oracle: Some(capture_worktree_oracle(root).unwrap()),
                ..Default::default()
            }
        })
        .collect();
    verify_seven_invariants(
        &r,
        &e,
        &SevenInvariantExpectations {
            expected_places: places,
            forbidden_git_object_substrings: if secret {
                vec![b"HOSTED_FANOUT_SECRET_7788".to_vec()]
            } else {
                vec![]
            },
            ..Default::default()
        },
    )
    .unwrap();
}
#[test]
fn p1c_hosted_fanout_cleanup_hydrated_secret_dirty_sigkill_reaping_and_branch_switch_parity() {
    let f = F::new();
    let out = ok(f.launch("cache", None, "cache"));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Auto-cleaned"))
            .count(),
        1
    );
    assert!(!f.path("cache").exists());
    f.counts((0, 0, 1, 0));
    verify(&f, false);
    fs::write(f.root.join(".gitignore"), "target/\n.env.vwt\n.env.local\n").unwrap();
    fs::write(f.root.join(".worktreeinclude"), ".env.local\n").unwrap();
    git(&f.root, &["add", ".gitignore", ".worktreeinclude"]);
    git(&f.root, &["commit", "-qm", "hydrate secret"]);
    fs::write(f.root.join(".env.local"), b"HOSTED_FANOUT_SECRET_7788").unwrap();
    let script = fs::read_to_string(f.home.join("probe.sh")).unwrap();
    fs::write(f.home.join("probe.sh"), script.replace("cache) mkdir", "cache) if [ -f .env.local ]; then test \"$(cat .env.local)\" = HOSTED_FANOUT_SECRET_7788; fi; mkdir")).unwrap();
    let out = ok(f.launch("secret-cache", None, "cache"));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Auto-cleaned"))
            .count(),
        1
    );
    assert!(!f.path("secret-cache").exists());
    f.counts((0, 0, 2, 0));
    verify(&f, true);
    ok(f.launch("dirty", None, "dirty"));
    assert!(f.path("dirty").join("artifact").exists());
    f.counts((0, 1, 2, 0));
    verify(&f, true);
    let mut held = f.held(1);
    held.child.kill().unwrap();
    held.child.wait().unwrap();
    fs::write(&held.release, "").unwrap();
    wait(|| held.exited.exists());
    wait(|| {
        matches!(
            vibe_wt::lease::inspect_worktree_lease_readonly(
                &f.root.join(".git"),
                &f.path("c-killed")
            ),
            Ok(Some((_, false)))
        )
    });
    f.counts((0, 1, 2, 1));
    let r = RepoContext::discover(&f.root).unwrap();
    let mut e = vibe_wt::WtEnv::empty();
    e.home = Some(f.home.clone());
    e.xdg_config_home = Some(f.home.join("xdg"));
    e.config_path = Some(f.home.join("absent"));
    e.offline = true;
    let error = verify_seven_invariants(&r, &e, &Default::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("invariant-6: unexpected leak DeadAgentLease"),
        "{error}"
    );
    ok(f.cmd().args(["--offline", "wt", "prune"]).output().unwrap());
    assert!(f.path("c-killed").exists());
    verify(&f, true);
    let o = ok(f
        .cmd()
        .args(["--offline", "wt", "branch"])
        .output()
        .unwrap());
    let text = String::from_utf8(o.stdout).unwrap();
    for h in ["BRANCH", "WHERE", "TARGET", "STATE"] {
        assert!(text.contains(h), "{text}");
    }
    for bad in ["Active {", "refs/heads/"] {
        assert!(!text.contains(bad), "{text}");
    }
    ok(f.cmd()
        .args(["--offline", "wt", "branch", "create", "other"])
        .output()
        .unwrap());
    verify(&f, true);
    let out = ok(f
        .cmd()
        .args(["--offline", "wt", "switch", "other", "--here"])
        .output()
        .unwrap());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.starts_with("Switched place main (wt0) to branch other\n  path: "),
        "{text}"
    );
    verify(&f, true);
}
#[test]
fn p1d_sigkill_child_reports_interrupted_retention() {
    let f = F::new();
    fs::write(f.home.join("probe.sh"), "kill -KILL $$\n").unwrap();
    let out = f.launch("interrupted", None, "");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Worktree retained (run interrupted):"),
        "{stderr}"
    );
    assert!(
        stderr.contains("(review with vwt merge or vwt remove)"),
        "{stderr}"
    );
    assert!(f.path("interrupted").exists());
    f.counts((0, 0, 0, 1));
}
#[test]
fn p1c_orchestrator_in_leased_parent_merges_finished_child_into_own_leased_place() {
    let f = F::new();
    let orch = f.home.join("orch.sh");
    let worker = f.home.join("worker.sh");
    fs::write(
        &worker,
        "set -eu\nprintf result > result\ngit add result\ngit commit -qm result\n",
    )
    .unwrap();
    fs::write(
        &orch,
        r#"set -eu
"$VIBE_BIN" agent worker +child=worker-1 +keep --no-prefix
(cd ../repo.worker-1 && "$VIBE_BIN" wt merge --target orch-parent)
test -f result
"#,
    )
    .unwrap();
    fs::write(f.settings.join("agents.toml"),format!("[launchers.orch]\nkind='claude'\ncommand=['sh',{}]\n[launchers.worker]\nkind='claude'\ncommand=['sh',{}]\n",serde_json::to_string(&orch).unwrap(),serde_json::to_string(&worker).unwrap())).unwrap();
    ok(f.cmd()
        .args(["agent", "orch", "+wt=orch-parent", "+keep", "--no-prefix"])
        .env("VIBE_BIN", env!("CARGO_BIN_EXE_vibe"))
        .output()
        .unwrap());
    assert_eq!(
        fs::read_to_string(f.path("orch-parent").join("result")).unwrap(),
        "result"
    );
    verify(&f, false);
}

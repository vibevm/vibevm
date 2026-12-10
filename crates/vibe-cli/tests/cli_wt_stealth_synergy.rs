//! Real Git checkouts sharing one external Vibe project.
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Barrier,
    thread,
};
use tempfile::TempDir;
use vibe_workspace::user_project::stealth::{
    checkout_key, exclude_owner_key_from_canonical, render_stealth_redirect,
};

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}
fn git(dir: &Path, args: &[&str]) -> String {
    ok(Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap())
}
struct Fixture {
    home: TempDir,
    root: PathBuf,
    specs: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let base = home.path().canonicalize().unwrap();
        let root = base.join("repo");
        let specs = base.join("specs");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "Fixture"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        git(&root, &["commit", "--allow-empty", "-qm", "base"]);
        let f = Self { home, root, specs };
        f.run(
            &f.root,
            &[
                "init",
                "--stealth",
                "--source-dir",
                f.root.to_str().unwrap(),
                "--vibe-dir",
                f.specs.to_str().unwrap(),
                "--stealth-alias",
                "svc",
                "--group",
                "org.demo",
                "--name",
                "svc",
            ],
        );
        fs::write(f.settings().join("agents.toml"), "[launchers.probe]\nkind='claude'\ncommand=['sh','-c','printf \"%s\\n\" \"$PWD\" \"$@\"','probe']\n").unwrap();
        f
    }
    fn settings(&self) -> PathBuf {
        self.home.path().join("settings")
    }
    fn command(&self, cwd: &Path) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        c.current_dir(cwd)
            .env("HOME", self.home.path())
            .env("VIBE_SETTINGS", self.settings())
            .env("VWT_CONFIG_PATH", self.home.path().join("absent"));
        c
    }
    fn run(&self, cwd: &Path, args: &[&str]) -> String {
        ok(self.command(cwd).args(args).output().unwrap())
    }
    fn link(&self, name: &str) -> PathBuf {
        let p = self.home.path().join(name);
        git(
            &self.root,
            &["worktree", "add", "-qb", name, p.to_str().unwrap()],
        );
        p
    }
    fn child(&self, parent: &Path, name: &str) -> PathBuf {
        let s = self.run(parent, &["--json", "wt", "switch", "--child", name]);
        PathBuf::from(
            serde_json::from_str::<Value>(&s).unwrap()["target_path"]
                .as_str()
                .unwrap(),
        )
    }
    fn local(&self, wt: &Path) {
        self.run(wt, &["user", "override", "materialize-local"]);
    }
    fn lane(&self, wt: &Path) -> PathBuf {
        self.specs
            .join("vibevm/vibespecs/boot/local")
            .join(format!("STEALTH-BOOT-{}.md", checkout_key(wt).unwrap()))
    }
    fn exclude(&self) -> String {
        fs::read_to_string(self.root.join(".git/info/exclude")).unwrap()
    }
    fn artifacts(&self, wt: &Path) -> Artifacts {
        self.local(wt);
        self.run(wt, &["agent", "probe"]);
        let mirror = self
            .specs
            .join(".vibe/mirrors")
            .join(checkout_key(wt).unwrap());
        fs::create_dir_all(mirror.join("openspec")).unwrap();
        fs::write(mirror.join("openspec/spec.md"), b"mirror").unwrap();
        let a = Artifacts {
            lane: self.lane(wt),
            mirror,
            section: format!(
                "# worktree {}",
                exclude_owner_key_from_canonical(&wt.canonicalize().unwrap())
            ),
        };
        a.check(self, true);
        a
    }
}
// Exercise the real Files screen rather than duplicating the private phase-A resolver.
#[test]
fn dir_prober_phase_a_detects_stealth_project_read_only() {
    let f = Fixture::new();
    let linked = f.link("linked");
    let manifest = fs::read(f.specs.join("vibe.toml")).unwrap();
    let bindings = fs::read(f.settings().join("override-bindings.toml")).unwrap();
    let script = r#"
import fcntl, json, os, pathlib, pty, select, signal, struct, sys, termios, time
exe, parent, target, settings = sys.argv[1:]
shadow = pathlib.Path(settings, 'tui/workspace-db/dir_meta_cache.json')
pid, fd = pty.fork()
if pid == 0:
    os.environ['TERM'] = 'xterm-256color'
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 160, 0, 0))
    os.execv(exe, [exe, 'files', '+full', parent])
try:
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if select.select([fd], [], [], 0.1)[0]:
            buf = os.read(fd, 65536)
            if b'\x1b[6n' in buf: os.write(fd, b'\x1b[1;1R')
            if b'\x1b[?u' in buf: os.write(fd, b'\x1b[?1u\x1b[?1;2c')
        if shadow.exists():
            row = json.loads(shadow.read_bytes()).get('entries', {}).get(target, {})
            if row.get('vibe_coord') == 'org.demo/svc' and row.get('worktree_branch') == 'linked': break
    else: raise AssertionError('No stealth badge for linked worktree in ' + str(shadow))
finally:
    os.kill(pid, signal.SIGTERM)
    os.waitpid(pid, 0)
"#;
    ok(Command::new("python3")
        .args(["-I", "-c", script, env!("CARGO_BIN_EXE_vibe")])
        .arg(f.home.path())
        .arg(&linked)
        .arg(f.settings())
        .env("HOME", f.home.path())
        .env("VIBE_SETTINGS", f.settings())
        .output()
        .unwrap());
    assert_eq!(fs::read(f.specs.join("vibe.toml")).unwrap(), manifest);
    assert_eq!(
        fs::read(f.settings().join("override-bindings.toml")).unwrap(),
        bindings
    );
    assert!(!linked.join("vibe.toml").exists());
    assert!(!linked.join("AGENTS.md").exists());
    assert!(!f.lane(&linked).exists());
}
struct Artifacts {
    lane: PathBuf,
    mirror: PathBuf,
    section: String,
}
impl Artifacts {
    fn check(&self, f: &Fixture, live: bool) {
        assert_eq!(self.lane.is_file(), live, "{}", self.lane.display());
        assert_eq!(self.mirror.join("openspec/spec.md").is_file(), live);
        assert_eq!(f.exclude().contains(&self.section), live);
        if !live {
            assert!(self.mirror.join(".mirror.lock").is_file())
        }
    }
}

#[test]
fn wt_agent_concurrent_worktrees_and_same_worktree_stealth_boot_lanes() {
    let f = Fixture::new();
    let sibling = f.link("sibling");
    let gate = Barrier::new(4);
    thread::scope(|s| {
        let mut jobs = vec![];
        for wt in [&f.root, &sibling, &f.root, &sibling] {
            jobs.push(s.spawn(|| {
                gate.wait();
                let args = f.run(wt, &["agent", "probe"]);
                assert!(args.lines().any(|arg| Path::new(arg) == f.lane(wt)));
            }));
        }
        for job in jobs {
            job.join().unwrap();
        }
    });
    for wt in [&f.root, &sibling] {
        assert_eq!(
            fs::read_to_string(f.lane(wt)).unwrap(),
            render_stealth_redirect(&f.specs, Some(wt))
        );
    }
    let local = f.lane(&sibling);
    let local = local.parent().unwrap();
    assert_eq!(fs::read_dir(local).unwrap().count(), 3);
    assert!(!local.join("STEALTH-BOOT.md").exists());
}
#[test]
fn wt_agent_pending_child_dry_run_uses_donor_for_parent_and_stealth_for_source() {
    let f = Fixture::new();
    let donor = f.link("parent");
    let oid = git(&donor, &["rev-parse", "HEAD"]);
    for source in ["implicit", "explicit", "separate-git"] {
        if source == "separate-git" {
            git(&f.specs, &["init", "-qb", "other"]);
        }
        for target in ["+child", "+wt"] {
            let mut args = vec!["agent", "probe", target, "--dry-run", "--json"];
            if source != "implicit" {
                args.extend(["--vibe-dir", f.specs.to_str().unwrap()]);
            }
            let plan: Value = serde_json::from_str(&f.run(&donor, &args)).unwrap();
            assert_eq!(plan["target_dir"], Value::Null);
            assert_eq!(plan["source_root"], f.specs.to_str().unwrap());
            assert_eq!(plan["delivery_mode"], "stealth-boot");
            assert_eq!(
                plan["source_kind"],
                if source == "implicit" {
                    "stealth-override"
                } else {
                    "explicit-vibe-dir"
                }
            );
            let parent = &plan["parent_worktree"];
            if target == "+child" {
                assert_eq!(parent["path"], donor.to_str().unwrap());
                assert_eq!(parent["branch"], "parent");
                assert_eq!(parent["oid"], oid);
            } else {
                assert!(parent.is_null());
            }
        }
    }
    assert!(!f.lane(&donor).exists());
    assert!(!f.root.join(".git/vwt").exists());
}
#[test]
fn wt_switch_child_propagates_materialize_local_preserving_dirty_openspec_and_dirty_managed_redirect()
 {
    let f = Fixture::new();
    f.local(&f.root);
    let managed = b"<!-- VIBE MANAGED STEALTH REDIRECT -->\nkeep my draft\n";
    fs::write(f.root.join("AGENTS.md"), managed).unwrap();
    git(&f.root, &["add", "-f", "AGENTS.md"]);
    fs::create_dir(f.root.join("openspec")).unwrap();
    fs::write(f.root.join("openspec/config.yaml"), b"dirty: yes\n").unwrap();
    let child = f.child(&f.root, "topic");
    assert_eq!(fs::read(child.join("AGENTS.md")).unwrap(), managed);
    assert_eq!(
        fs::read(child.join("openspec/config.yaml")).unwrap(),
        b"dirty: yes\n"
    );
    assert_eq!(
        fs::read_to_string(child.join("GEMINI.md")).unwrap(),
        render_stealth_redirect(&f.specs, Some(&child))
    );
    assert!(f.exclude().contains(&exclude_owner_key_from_canonical(
        &child.canonicalize().unwrap()
    )));
    assert!(!child.join("vibe.toml").exists());
    assert!(!child.join("vibevm/vibedeps").exists());
}
#[test]
fn wt_remove_recursive_prune_and_agent_remove_clean_exclude_mirrors_and_boot_lane_preserving_siblings()
 {
    let f = Fixture::new();
    let primary = f.artifacts(&f.root);
    let sibling = f.link("sibling");
    let keep = f.artifacts(&sibling);
    fs::write(sibling.join("unintegrated"), b"new work").unwrap();
    git(&sibling, &["add", "unintegrated"]);
    git(&sibling, &["commit", "-qm", "unintegrated"]);
    let child = f.child(&f.root, "parent");
    let parent = f.artifacts(&child);
    let grand = f.child(&child, "grand");
    let leaf = f.artifacts(&grand);
    f.run(
        &f.root,
        &["wt", "remove", "--recursive", "--foreground", "parent"],
    );
    parent.check(&f, false);
    leaf.check(&f, false);
    keep.check(&f, true);
    let single = f.child(&f.root, "single");
    let single_artifacts = f.artifacts(&single);
    f.run(&f.root, &["wt", "remove", "--foreground", "single"]);
    single_artifacts.check(&f, false);
    let orphan = f.child(&f.root, "orphan");
    let orphan_artifacts = f.artifacts(&orphan);
    let stale = f.child(&f.root, "stale");
    let gone = f.artifacts(&stale);
    fs::remove_dir_all(&stale).unwrap();
    let live = f.child(&f.root, "integrated");
    let integrated = f.artifacts(&live);
    git(&f.root, &["worktree", "remove", orphan.to_str().unwrap()]);
    f.run(&f.root, &["wt", "prune", "--min-age", "0s", "--dry-run"]);
    orphan_artifacts.check(&f, true);
    gone.check(&f, true);
    integrated.check(&f, true);
    f.run(&f.root, &["wt", "prune", "--min-age", "0s", "--foreground"]);
    orphan_artifacts.check(&f, false);
    gone.check(&f, false);
    integrated.check(&f, false);
    keep.check(&f, true);
    let run = f.run(&f.root, &["agent", "probe", "+child=leased", "+remove"]);
    let cwd = Path::new(run.lines().next().unwrap());
    assert!(!cwd.exists());
    let lane = run.lines().find(|l| l.contains("STEALTH-BOOT-")).unwrap();
    assert!(!Path::new(lane).exists());
    assert!(!f.exclude().contains(&exclude_owner_key_from_canonical(cwd)));
    primary.check(&f, true);
    keep.check(&f, true);
}

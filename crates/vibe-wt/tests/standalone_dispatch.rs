//! Exercise the real CLI boundary; never run operations against the source checkout.
#[path = "standalone_dispatch/disk_usage.rs"]
mod disk_usage;
#[path = "standalone_dispatch/maintenance.rs"]
mod maintenance;
#[path = "standalone_dispatch/polish.rs"]
mod polish;
#[path = "standalone_dispatch/terminal.rs"]
mod terminal;
use serde_json::Value;
#[cfg(unix)]
use std::time::Instant;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

struct Repo {
    dir: TempDir,
    root: PathBuf,
}
impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["commit", "--allow-empty", "-qm", "base"]);
        Self { dir, root }
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
        cmd.current_dir(&self.root)
            .env("HOME", self.dir.path())
            .env("XDG_CONFIG_HOME", self.dir.path())
            .env_remove("ORCA_TERMINAL_HANDLE")
            .env_remove("VWT_CONFIG_PATH")
            .env_remove("VWT_DIRECTIVE_CD_FILE")
            .env_remove("VWT_PLAIN");
        cmd
    }
    fn out(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_slice(&ok(self.cmd().arg("--json").args(args).output().unwrap()).stdout)
            .unwrap()
    }
}
fn ok(o: Output) -> Output {
    assert!(
        o.status.success(),
        "{} {}",
        String::from_utf8_lossy(&o.stderr),
        String::from_utf8_lossy(&o.stdout)
    );
    o
}
fn git(path: &Path, args: &[&str]) -> String {
    String::from_utf8(
        ok(Command::new("git")
            .current_dir(path)
            .args(args)
            .output()
            .unwrap())
        .stdout,
    )
    .unwrap()
    .trim()
    .into()
}
#[test]
fn output_modes_and_shell_consent() {
    let r = Repo::new();
    for prefix in [&[][..], &["--plain"], &["--simple"]] {
        let mut args = prefix.to_vec();
        args.extend(["eval", "{branch}"]);
        let o = ok(r.out(&args));
        assert_eq!(String::from_utf8(o.stdout).unwrap().trim(), "main");
        assert!(!o.stderr.contains(&27) && !o.stderr.contains(&13));
    }
    assert_eq!(r.json(&["eval", "{branch}"])["rendered"], "main");
    let rc = r.dir.path().join(".bashrc");
    let orig = b"# existing\n";
    fs::write(&rc, orig).unwrap();
    for arg in ["--dry-run", "-y"] {
        let o = r.out(&["shell", "install", "bash", arg]);
        assert_eq!(o.status.success(), arg == "--dry-run");
        assert!(String::from_utf8_lossy(&o.stderr).contains(".bashrc"));
        assert_eq!(fs::read(&rc).unwrap(), orig);
    }
    ok(r.out(&["shell", "install", "bash", "--apply"]));
    assert!(
        fs::read_to_string(&rc)
            .unwrap()
            .contains("# >>> vwt shell init >>>")
    );
    ok(r.out(&["shell", "uninstall", "bash", "--apply"]));
    assert_eq!(fs::read(rc).unwrap(), orig);
    assert_eq!(
        String::from_utf8(
            ok(r.out(&[
                "internal", "complete", "--shell", "bash", "--index", "1", "--", "switch", "mai"
            ]))
            .stdout
        )
        .unwrap()
        .trim(),
        "main"
    );
}
#[test]
fn real_hook_child_and_badge() {
    let r = Repo::new();
    fs::write(
        r.root.join(".vwt.toml"),
        "[hooks]\npost_init = ['echo actual-child-output']\n",
    )
    .unwrap();
    r.json(&["-y", "init", "--background", "--wait"]);
    let index = r.json(&["hooks", "status"]);
    let row = index["worktrees"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    let id = row["latest"].as_str().unwrap();
    assert_eq!(
        r.json(&["hooks", "status", id, "--wait"])["state"],
        "succeeded"
    );
    assert!(
        String::from_utf8(ok(r.out(&["hooks", "logs", id])).stdout)
            .unwrap()
            .contains("actual-child-output")
    );
    r.json(&["hooks", "cancel", id]);
    assert_eq!(r.json(&["list"])["worktrees"][0]["hook"], "succeeded");
}
#[test]
fn host_boundary_uses_explicit_transport_and_policy() {
    use clap::Parser;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use vibe_wt::{
        HostHooks, WtCli, WtEnv,
        forge::{ForgeError, HttpTransport, Reply},
        run_from_args_with_host,
    };
    struct Fake(AtomicUsize);
    impl HttpTransport for Fake {
        fn get(
            &self,
            _: &url::Url,
            _: &str,
            _: Option<&vibe_wt::env::SecretToken>,
        ) -> Result<Reply, ForgeError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Err(ForgeError::NotFound)
        }
    }
    let r = Repo::new();
    git(
        &r.root,
        &[
            "remote",
            "add",
            "origin",
            "https://gitverse.ru/example/project.git",
        ],
    );
    let fake = Fake(AtomicUsize::new(0));
    let agent = |_: &Path| panic!("noninteractive invocation cannot launch agent");
    for offline in [true, false] {
        let host = HostHooks {
            transport: Some(&fake),
            exec_agent: Some(&agent),
            open_full: None,
            on_removed: None,
            display_override: Some(vibe_wt::display::DisplayPolicy::Plain),
            offline,
        };
        let mut c = WtCli::try_parse_from(["vwt", "switch", "pr:7"]).unwrap();
        c.chdir = Some(r.root.clone());
        assert!(run_from_args_with_host(c, &WtEnv::empty(), &host).is_err());
        assert_eq!(fake.0.load(Ordering::Relaxed), usize::from(!offline));
    }
}
#[test]
fn local_steps_and_remote_publish() {
    let r = Repo::new();
    let p = &r.root;
    let bare = r.dir.path().join("remote.git");
    git(p, &["init", "--bare", bare.to_str().unwrap()]);
    git(p, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(p, &["push", "origin", "main"]);
    let base = git(p, &["rev-parse", "main"]);
    git(p, &["switch", "-qc", "feature"]);
    for msg in ["one", "two"] {
        fs::write(p.join("file"), msg).unwrap();
        git(p, &["add", "file"]);
        git(p, &["commit", "-qm", msg]);
    }
    assert_eq!(
        r.json(&["step", "diff", "main", "--files"])["diff"],
        "file\n"
    );
    r.json(&["step", "rebase", "main"]);
    r.json(&["step", "squash", "main"]);
    let tip = git(p, &["rev-parse", "HEAD"]);
    r.json(&["step", "push", "main"]);
    assert_eq!(git(p, &["rev-parse", "main"]), tip);
    assert_eq!(git(&bare, &["rev-parse", "main"]), base);
    r.json(&["step", "push", "--remote", "origin", "--to", "main"]);
    assert_eq!(git(&bare, &["rev-parse", "main"]), tip);
    r.json(&["step", "publish", "--remote", "origin", "--to", "review"]);
    assert_eq!(git(&bare, &["rev-parse", "review"]), tip);
}
#[cfg(unix)]
fn executable(p: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(p, body).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}
#[cfg(unix)]
#[test]
fn stale_lease_after_observation() {
    let r = Repo::new();
    let p = &r.root;
    let bare = r.dir.path().join("bare");
    git(p, &["init", "--bare", bare.to_str().unwrap()]);
    git(p, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(p, &["push", "origin", "main"]);
    git(p, &["commit", "--allow-empty", "-qm", "interloper"]);
    git(p, &["push", "origin", "HEAD:refs/heads/other"]);
    let concurrent = git(p, &["rev-parse", "HEAD"]);
    git(p, &["commit", "--allow-empty", "-qm", "mine"]);
    let bin = r.dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let real = String::from_utf8(
        ok(Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap())
        .stdout,
    )
    .unwrap();
    executable(
        &bin.join("git"),
        "#!/bin/sh\nif [ \"$1\" = ls-remote ]; then\n \"$REAL_GIT\" \"$@\" || exit 1\n exec \"$REAL_GIT\" --git-dir=\"$BARE\" update-ref refs/heads/main \"$CONCURRENT\"\nfi\nexec \"$REAL_GIT\" \"$@\"\n",
    );
    let path = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let o = r
        .cmd()
        .env("PATH", path)
        .env("REAL_GIT", real.trim())
        .env("BARE", &bare)
        .env("CONCURRENT", &concurrent)
        .args(["step", "publish", "--to", "main", "--force-with-lease"])
        .output()
        .unwrap();
    assert!(!o.status.success(), "remote unexpectedly overwritten");
    assert_eq!(git(&bare, &["rev-parse", "main"]), concurrent);
}
#[cfg(unix)]
#[test]
fn statusline_never_executes_git() {
    let r = Repo::new();
    let bin = r.dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let marker = bin.join("called");
    executable(&bin.join("git"), "#!/bin/sh\n: > \"$CALLED\"\nexit 1\n");
    let read = || {
        serde_json::from_slice::<Value>(
            &ok(r
                .cmd()
                .env("PATH", &bin)
                .env("CALLED", &marker)
                .args(["statusline", "--format", "json"])
                .output()
                .unwrap())
            .stdout,
        )
        .unwrap()
    };
    assert!(read()["status"].is_null());
    r.json(&["list"]);
    let mut timings = Vec::new();
    for _ in 0..21 {
        let t = Instant::now();
        assert_eq!(read()["status"]["branch"], "main");
        timings.push(t.elapsed());
    }
    timings.sort();
    assert!(!marker.exists());
    assert!(timings[19].as_millis() < 20, "p95 {:?}", timings[19]);
}
#[cfg(unix)]
#[test]
fn deleted_cwd_recovers_but_does_not_run_mutation() {
    let r = Repo::new();
    let directive = r.dir.path().join("cd");
    for verb in ["recover", "list", "step"] {
        let lost = r.root.join("gone");
        fs::create_dir(&lost).unwrap();
        let o = Command::new("sh")
            .current_dir(&lost)
            .env("VWT_SHELL_CWD", &lost)
            .env("VWT_DIRECTIVE_CD_FILE", &directive)
            .env("VWT_REPO_ROOT", &r.root)
            .env("HOME", r.dir.path())
            .args([
                "-c",
                "rmdir \"$VWT_SHELL_CWD\" && exec \"$@\"",
                "sh",
                env!("CARGO_BIN_EXE_vwt"),
                verb,
            ])
            .args(if verb == "step" {
                vec!["squash"]
            } else {
                vec![]
            })
            .output()
            .unwrap();
        assert_eq!(
            o.status.success(),
            verb != "step",
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert_eq!(
            Path::new(&fs::read_to_string(&directive).unwrap()),
            r.root.canonicalize().unwrap()
        );
        assert_eq!(git(&r.root, &["for-each-ref", "refs/vwt/backup"]), "");
    }
}

#![deny(unsafe_code)]
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim().to_owned()
}
fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{args:?}: {}", text(&o.stderr));
    text(&o.stdout)
}
struct Fixture {
    _temp: TempDir,
    home: PathBuf,
    repo: PathBuf,
    borrowed: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let repo = home.join("repo");
        let borrowed = home.join("borrowed");
        let settings = home.join("settings");
        fs::create_dir(&settings).unwrap();
        git(&home, &["init", "-q", "-b", "main", "repo"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        git(&repo, &["config", "user.email", "fixture@example.invalid"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        git(&repo, &["commit", "--allow-empty", "-qm", "base"]);
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-qb",
                "borrowed",
                borrowed.to_str().unwrap(),
            ],
        );
        let script = home.join("probe.sh");
        fs::write(
            &script,
            "#!/bin/sh\nset -eu\npwd -P > \"$HOME/sentinel\"\nexit 0\n",
        )
        .unwrap();
        fs::write(
            settings.join("agents.toml"),
            format!(
                "[launchers.probe]\nkind='claude'\ncommand=['sh',{}]\n",
                serde_json::to_string(&script).unwrap()
            ),
        )
        .unwrap();
        Self {
            _temp: temp,
            home,
            repo,
            borrowed,
        }
    }
    fn command(&self, exe: &str) -> Command {
        let mut cmd = Command::new(exe);
        cmd.current_dir(&self.repo)
            .env("VIBE_SETTINGS", self.home.join("settings"))
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join("config"))
            .env("VWT_CONFIG_PATH", self.home.join("missing.toml"));
        cmd
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_vibe"))
            .args(args)
            .stdin(Stdio::piped())
            .output()
            .unwrap()
    }
}
const MERGE: &[&str] = &[
    "wt",
    "--yes",
    "agent",
    "probe",
    "--worktree",
    "borrowed",
    "+merge",
    "--no-prefix",
];
#[test]
fn borrowed_plus_merge_refuses_before_launch_in_non_tty_even_with_yes_and_bare_first_worktree_is_not_primary()
 {
    let f = Fixture::new();
    assert!(f.borrowed.is_dir());
    let sentinel = f.home.join("sentinel");
    let ctrl = f.run(&[
        "wt",
        "--yes",
        "agent",
        "probe",
        "+wt=ctrl-ok",
        "+keep",
        "--no-prefix",
    ]);
    assert!(ctrl.status.success(), "{}", text(&ctrl.stderr));
    assert!(sentinel.exists());
    fs::remove_file(&sentinel).unwrap();
    let out = f.run(MERGE);
    assert!(!out.status.success());
    assert!(!sentinel.exists());
    assert!(String::from_utf8_lossy(&out.stderr).contains("before launch"));
    let direct = f.run(&["agent", "probe", "+wt=borrowed", "+merge", "--no-prefix"]);
    assert!(!direct.status.success() && !sentinel.exists());
    assert!(text(&direct.stderr).contains("before launch"), "{direct:?}");
    let audit = f.repo.join(".git/vwt");
    let before = audit_snapshot(&audit);
    let dry = f.run(&[&MERGE[..4], &["--dry-run"], &MERGE[4..]].concat());
    assert!(!dry.status.success() && !sentinel.exists());
    assert!(text(&dry.stderr).contains("before launch"), "{dry:?}");
    assert_eq!(before, audit_snapshot(&audit));
    bare_remove(&f);
}

fn audit_snapshot(path: &Path) -> Vec<(PathBuf, std::time::SystemTime, u64)> {
    let mut entries = Vec::new();
    if path.exists() {
        let meta = path.symlink_metadata().unwrap();
        entries.push((path.to_owned(), meta.modified().unwrap(), meta.len()));
        if meta.is_dir() {
            for item in fs::read_dir(path).unwrap() {
                entries.extend(audit_snapshot(&item.unwrap().path()));
            }
        }
    }
    entries.sort();
    entries
}

fn bare_remove(f: &Fixture) {
    let project = f.home.join("project");
    fs::create_dir(&project).unwrap();
    git(&project, &["init", "--bare", "-q", "-b", "main", ".bare"]);
    git(&project, &["clone", "-q", ".bare", "seed"]);
    let seed = project.join("seed");
    git(
        &seed,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-qm",
            "base",
        ],
    );
    git(&seed, &["push", "-q", "origin", "HEAD:main"]);
    git(
        &project.join(".bare"),
        &["worktree", "add", "-q", "../donor-main", "main"],
    );
    let donor = project.join("donor-main");
    let record = f.home.join("probe_record.sh");
    fs::write(
        &record,
        r#"set -eu
pwd -P > "$HOME/launched_path.txt"
git worktree list --porcelain > "$HOME/porcelain.txt"
exit 0
"#,
    )
    .unwrap();
    fs::write(
        f.home.join("settings/agents.toml"),
        format!(
            "[launchers.probe_record]\nkind='claude'\ncommand=['sh',{}]\n",
            serde_json::to_string(&record).unwrap()
        ),
    )
    .unwrap();
    let out = f
        .command(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(&donor)
        .args([
            "agent",
            "probe_record",
            "+wt=bare-run",
            "+remove",
            "--no-prefix",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let path = PathBuf::from(
        fs::read_to_string(f.home.join("launched_path.txt"))
            .unwrap()
            .trim(),
    );
    let listed = fs::read_to_string(f.home.join("porcelain.txt")).unwrap();
    assert!(
        listed
            .lines()
            .any(|line| line == format!("worktree {}", path.display()))
    );
    assert!(!path.exists() && donor.is_dir());
}

fn pty(f: &Fixture, case: &str, args: &[&str]) -> Output {
    let script = r#"
import errno, fcntl, os, pty, select, signal, struct, subprocess, sys, termios, time
case, exe, *args=sys.argv[1:]
pid,fd=pty.fork()
if pid==0:
    fcntl.ioctl(0,termios.TIOCSWINSZ,struct.pack('HHHH',32,160,0,0))
    os.environ['TERM']='xterm-256color'
    os.execv(exe,[exe,*args])
out=b''; sent=False; opened=False; deadline=time.monotonic()+25
try:
    while time.monotonic()<deadline:
        if not select.select([fd],[],[],0.1)[0]: continue
        try: chunk=os.read(fd,65536)
        except OSError as e:
            if e.errno==errno.EIO: break
            raise
        if not chunk: break
        out+=chunk
        if b'\x1b[6n' in chunk: os.write(fd,b'\x1b[1;1R')
        if b'\x1b[?u' in chunk: os.write(fd,b'\x1b[?1u\x1b[?1;2c')
        if case=='create':
            if not opened and b'borrowed' in out and b'Select for agent' in out:
                os.write(fd,b'\x0e'); opened=True; start=len(out)
            # Wait for both the empty branch field and the launch action after Ctrl+N.
            if opened and not sent and b'Automatic name' in out[start:] and b'Create and launch' in out[start:]:
                os.write(fd,b'ctrl-n-branch\r'); sent=True
        elif case!='primary' and not sent and b'and keep folder? [y/N]' in out:
            if case=='drift':
                subprocess.run(['git','-C','../borrowed','commit','--allow-empty','-qm','external'],check=True)
            os.write(fd,b'n\n' if case=='decline' else b'y\n'); sent=True
    else: raise AssertionError(('timeout',out[-3000:]))
    code=os.waitstatus_to_exitcode(os.waitpid(pid,0)[1]); pid=0
    assert case=='primary' or sent,out[-3000:]
    sys.stdout.buffer.write(out)
    sys.exit(code)
finally:
    if pid:
        try: os.kill(pid,signal.SIGKILL); os.waitpid(pid,0)
        except ProcessLookupError: pass
    os.close(fd)
"#;
    f.command("python3")
        .args(["-I", "-c", script, case, env!("CARGO_BIN_EXE_vibe")])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn borrowed_plus_merge_interactive_pty_prompts_keeps_folder_and_refuses_primary_before_launch() {
    let f = Fixture::new();
    let sentinel = f.home.join("sentinel");
    let primary = pty(&f, "primary", &["agent", "probe", "+wt=main", "+merge"]);
    assert!(!primary.status.success() && !sentinel.exists());
    assert!(
        text(&primary.stdout).contains("before launch"),
        "{primary:?}"
    );
    fs::write(
        f.home.join("probe.sh"),
        r#"set -eu
pwd -P > "$HOME/sentinel"
git commit --allow-empty -qm topic
"#,
    )
    .unwrap();
    let base = git(&f.repo, &["rev-parse", "main"]);
    for case in ["decline", "drift", "confirm"] {
        let out = pty(&f, case, MERGE);
        let output = text(&out.stdout);
        assert!(output.contains("and keep folder? [y/N]"), "{out:?}");
        assert_eq!(out.status.success(), case != "drift", "{case}: {out:?}");
        if case == "drift" {
            assert!(
                output.contains("HEAD moved during confirmation"),
                "{output}"
            );
        }
        assert_eq!(
            Path::new(fs::read_to_string(&sentinel).unwrap().trim()),
            f.borrowed
        );
        fs::remove_file(&sentinel).unwrap();
        let head = git(&f.repo, &["rev-parse", "borrowed"]);
        assert_ne!(base, head);
        assert_eq!(
            &git(&f.repo, &["rev-parse", "main"]),
            if case == "confirm" { &head } else { &base }
        );
        assert!(f.borrowed.is_dir());
    }
}

#[test]
fn bare_vibe_wt_outside_tty_prints_task_grouped_usage_and_exits_2_and_pty_ctrl_n_creates_worktree()
{
    let f = Fixture::new();
    for alias in ["wt", "worktree"] {
        let out = f.run(&[alias]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty());
        for heading in [
            "Worktrees:",
            "Changes & Integration:",
            "Inspection & Recovery:",
            "Agents & Maintenance:",
            "vibe wt --help",
        ] {
            assert!(text(&out.stderr).contains(heading), "{out:?}");
        }
    }
    let save = f.run(&["wt", "--default-mode", "zen"]);
    assert!(save.status.success(), "{save:?}");
    let out = pty(
        &f,
        "create",
        &["agent", "probe", "+wtui", "+zen", "+keep", "--no-prefix"],
    );
    assert!(out.status.success(), "{out:?}");
    let path = PathBuf::from(fs::read_to_string(f.home.join("sentinel")).unwrap().trim());
    assert!(path.is_dir() && path != f.repo && path != f.borrowed);
    assert_eq!(git(&path, &["branch", "--show-current"]), "ctrl-n-branch");
}

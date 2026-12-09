//! Standalone launch boundaries with an isolated executable directory and repository.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

struct Installation {
    root: TempDir,
    vwt: PathBuf,
}
impl Installation {
    fn new() -> Self {
        let bin = Path::new(env!("CARGO_BIN_EXE_vwt"));
        // Link on the binary's own volume; no writable executable during parallel tests.
        let root = tempfile::tempdir_in(bin.parent().unwrap()).unwrap();
        let vwt = root
            .path()
            .join(if cfg!(windows) { "vwt.exe" } else { "vwt" });
        fs::hard_link(bin, &vwt).unwrap();
        Self { root, vwt }
    }
    fn command(&self, program: &Path) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(self.root.path())
            .env("HOME", self.root.path())
            .env("XDG_CONFIG_HOME", self.root.path().join("config"))
            .env_remove("ORCA_TERMINAL_HANDLE")
            .env_remove("VIBE_VWT_DELEGATED")
            .env_remove("VWT_CONFIG_PATH")
            .env_remove("VWT_PLAIN");
        cmd
    }
    fn isolated(&self, args: &[&str]) -> Output {
        self.command(&self.vwt)
            .env("PATH", self.root.path())
            .args(args)
            .output()
            .unwrap()
    }
    #[cfg(unix)]
    fn sibling(&self, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let p = self.root.path().join("vibe");
        fs::write(&p, script).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
#[cfg(unix)]
fn vfs1_vwt_forwards_plus_full_zen_and_default_mode_with_loop_guard() {
    let install = Installation::new();
    install.sibling("#!/bin/sh\nprintf '%s\\n' \"$VIBE_VWT_DELEGATED\" \"$@\"\nexit 19\n");
    for args in [
        vec!["-C", "+zen", "--quiet", "+full"],
        vec!["--config=my config", "+zen"],
        vec!["--default-mode", "simple"],
    ] {
        let o = install.isolated(&args);
        assert_eq!(o.status.code(), Some(19), "{}", stderr(&o));
        let expected: Vec<_> = ["1", "wt"].into_iter().chain(args).collect();
        assert_eq!(
            String::from_utf8(o.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            expected
        );
    }
    let o = install
        .command(&install.vwt)
        .env("VIBE_VWT_DELEGATED", "1")
        .arg("+full")
        .output()
        .unwrap();
    assert!(!o.status.success() && o.stdout.is_empty());
    assert!(stderr(&o).contains("recursive"));
}

#[test]
fn vfs1_vwt_missing_sibling_reports_actionable_error_and_plus_simple_runs_locally() {
    let install = Installation::new();
    let o = install.isolated(&["+zen"]);
    assert!(
        !o.status.success() && stderr(&o).contains("install vibe"),
        "{}",
        stderr(&o)
    );
    let o = install.isolated(&["+simple"]);
    assert!(
        !o.status.success() && stderr(&o).contains("use vwt list"),
        "{}",
        stderr(&o)
    );
}

// A real PTY exercises the picker return, terminal teardown and dispatch together.
#[cfg(all(unix, feature = "tui"))]
#[test]
fn vfs1_open_full_hook_fires_with_selected_path_and_zero_switch_side_effects() {
    let install = Installation::new();
    let root = install.root.path();
    let selected = root.join("selected worktree");
    let git = |args: &[&str]| {
        let o = install
            .command(Path::new("git"))
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", stderr(&o));
    };
    git(&["init", "-qb", "aaa-primary"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "--allow-empty",
        "-qm",
        "base",
    ]);
    git(&[
        "worktree",
        "add",
        "-qb",
        "zzz-selected",
        selected.to_str().unwrap(),
    ]);
    install.sibling("#!/bin/sh\nprintf '%s\\n' \"$VIBE_VWT_DELEGATED\" \"$@\" > called\nprintf 'SIBLING_ACTIVE'\n");
    let o = install
        .command(Path::new("python3"))
        .args([
            "-I",
            "-c",
            r#"
import errno, fcntl, os, pty, select, signal, struct, sys, termios, time
pid, fd = pty.fork()
if pid == 0:
    fcntl.ioctl(2, termios.TIOCSWINSZ, struct.pack('HHHH',24,120,0,0))
    os.execl(sys.argv[1], 'vwt', '+simple')
seen = bytearray()
sent = False
deadline = time.monotonic() + 15
try:
    while True:
        left = deadline - time.monotonic()
        assert left > 0 and select.select([fd], [], [], left)[0], repr(seen[-2000:])
        try: chunk = os.read(fd, 65536)
        except OSError as err:
            if err.errno == errno.EIO: break
            raise
        if not chunk: break
        seen.extend(chunk)
        if not sent and b'zzz-selected' in seen:
            os.write(fd, b'\x1b[Bf')
            sent = True
    assert sent, repr(seen)
    pop, leave, launched = [seen.find(s) for s in (b'\x1b[<1u',b'\x1b[?1049l',b'SIBLING_ACTIVE')]
    assert 0 <= pop < leave < launched, repr(seen[-2000:])
finally:
    os.close(fd)
    try: os.kill(pid, signal.SIGKILL)
    except ProcessLookupError: pass
    _, status = os.waitpid(pid, 0)
assert os.waitstatus_to_exitcode(status) == 0, status
"#,
        ])
        .arg(&install.vwt)
        .env("VWT_DIRECTIVE_CD_FILE", root.join("cd"))
        .env("TERM", "xterm-256color")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        fs::read_to_string(root.join("called")).unwrap(),
        format!(
            "1\nwt\n-C\n{}\n+full\n",
            selected.canonicalize().unwrap().display()
        )
    );
    assert!(!root.join("cd").exists());
    assert!(!selected.join(".vwt").exists());
}

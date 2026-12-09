//! Real launcher boundaries: preview, non-interactive rejection and terminal ownership.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn ok(out: Output) -> Vec<u8> {
    assert!(out.status.success(), "{out:?}");
    out.stdout
}
fn git(dir: &Path, args: &[&str]) {
    ok(Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap());
}
fn fixture() -> TempDir {
    let home = tempfile::tempdir().unwrap();
    let repo = home.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Tester",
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
    home
}
fn cmd(home: &Path, exe: &str) -> Command {
    let mut c = Command::new(exe);
    c.current_dir(home.join("repo"))
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join("config"));
    c
}
#[test]
fn wtw5_preview_matrix_and_non_tty_refusal() {
    let home = fixture();
    let home = home.path();
    let settings = home.join("settings");
    for present in [false, true] {
        if present {
            fs::create_dir(&settings).unwrap();
            let mut perms = fs::metadata(&settings).unwrap().permissions();
            perms.set_readonly(true);
            fs::set_permissions(&settings, perms).unwrap();
        }
        for mode in [None, Some("+simple"), Some("+full"), Some("+zen")] {
            let mut c = cmd(home, env!("CARGO_BIN_EXE_vibe"));
            c.args(["agent", "claude", "+wtui"]).args(mode);
            let plan: serde_json::Value = serde_json::from_slice(&ok(c
                .args(["--dry-run", "--json", "--", "+simple"])
                .output()
                .unwrap()))
            .unwrap();
            assert_eq!(plan["worktree_target"], "picker");
            assert!(plan["target_dir"].is_null());
            assert_eq!(plan["argv"], serde_json::json!(["+simple"]));
            if present {
                assert_eq!(fs::read_dir(&settings).unwrap().count(), 0);
            } else {
                assert!(!settings.exists());
            }
        }
    }
    for mode in ["+simple", "+full", "+zen"] {
        let o = cmd(home, env!("CARGO_BIN_EXE_vibe"))
            .args(["agent", "claude", "+wtui", mode])
            .output()
            .unwrap();
        assert!(!o.status.success());
        assert!(
            String::from_utf8_lossy(&o.stderr).contains("interactive terminal"),
            "{o:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn wtw5_pty_cancel_and_choose_after_terminal_teardown() {
    let home = fixture();
    let root = home.path();
    let settings = root.join("settings");
    fs::create_dir(&settings).unwrap();
    git(
        &root.join("repo"),
        &["worktree", "add", "-qb", "chosen", "../z-linked"],
    );
    fs::write(settings.join("agents.toml"),"[launchers.probe]\nkind='claude'\ncommand=['sh','-c','pwd >> \"$HOME/record\"; stty -g >> \"$HOME/record\"; printf LAUNCH_MARKER']\n").unwrap();
    // Python's Unix PTY module gives the child a controlling terminal. Synchronize on the
    // actual rendered checkout, not a sleep; answer terminal capability queries as needed.
    let script = r#"
import errno, fcntl, os, pty, select, signal, struct, subprocess, sys, termios, time
exe, key = sys.argv[1:]
ready, start = os.pipe()
pid, fd = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH',32,140,0,0))
    os.environ['TERM']='xterm-256color'
    os.close(start); os.read(ready,1); os.close(ready)
    os.execv(exe,[exe,'agent','probe','+wtui','+zen','+keep','--no-prefix'])
mode=subprocess.check_output(['stty','-g'],stdin=fd).strip()
os.close(ready); os.write(start,b'+'); os.close(start)
out=b''; sent=False; deadline=time.monotonic()+25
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
        if not sent and b'z-linked' in out and b'Select for agent' in out:
            os.write(fd,{'q':b'vhcz][q','esc':b'\x1b','choose':b'\x1b[B\r'}[key]); sent=True
    else: raise AssertionError(('timeout',out[-3000:]))
    assert sent and os.waitstatus_to_exitcode(os.waitpid(pid,0)[1])==0,out[-3000:]
    pid=0
    record=os.path.join(os.environ['HOME'],'record')
    if key=='choose':
        assert open(record,'rb').read().splitlines()==[os.fsencode(os.path.realpath('../z-linked')),mode]
        assert 0 <= out.rfind(b'\x1b[?1049l') < out.index(b'LAUNCH_MARKER')
        if b'\x1b[>' in out: assert b'\x1b[<' in out[:out.index(b'LAUNCH_MARKER')]
    else: assert not os.path.exists(record)
    assert not os.path.exists(os.path.join(os.environ['VIBE_SETTINGS'],'prefs.toml'))
finally:
    if pid:
        try: os.kill(pid, signal.SIGKILL); os.waitpid(pid,0)
        except ProcessLookupError: pass
    os.close(fd)
"#;
    for key in ["q", "esc", "choose"] {
        ok(cmd(root, "python3")
            .args(["-I", "-c", script, env!("CARGO_BIN_EXE_vibe"), key])
            .output()
            .unwrap());
    }
}

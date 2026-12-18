specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use std::process::{Command, Stdio};

#[test]
fn vibe_wt_non_tty_usage_lists_wave2_canonical_verbs() {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .arg("wt")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    use clap::CommandFactory;
    let standalone = vibe_wt::WtCli::command().render_long_help().to_string();
    for expected in [
        "  Changes & Integration: diff, squash, rebase, advance, merge, publish",
        "  Worktrees:             switch, init, remove, relocate, swap, sleep, wake, branch",
        "  Inspection & Recovery: status, list, family, undo, trash, df, doctor",
        "  Agents & Maintenance:  agent, prune, hooks, resources, shell, for-each",
    ] {
        assert!(
            stderr.lines().any(|line| line == expected)
                && standalone.lines().any(|line| line == expected),
            "missing {expected:?}: {stderr}"
        );
    }
    assert!(!stderr.contains("step squash"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn plus_wtui_plus_simple_blocks_ctrl_x_f11_and_ctrl_e_and_launches_selected_path() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let settings = home.join("settings");
    let repo = home.join("repo");
    let wt_borrowed = home.join("borrowed");
    let sentinel_path = home.join("sentinel");
    fs::create_dir(&settings).unwrap();
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["commit", "--no-gpg-sign", "--allow-empty", "-qm", "base"],
        &["worktree", "add", "-qb", "borrowed", "../borrowed"],
    ] {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    }
    fs::write(
        settings.join("agents.toml"),
        r#"[launchers.probe]
kind='claude'
command=['sh','-c','pwd -P > "$HOME/sentinel"']
"#,
    )
    .unwrap();
    let driver = r#"
import codecs, errno, fcntl, os, pty, select, signal, struct, sys, termios, time
from pathlib import Path

# Apply differential writes to cells, retaining partial UTF-8 and CSI across reads.
grid = [[' '] * 120 for _ in range(32)]
row = col = 0
decoder = codecs.getincrementaldecoder('utf-8')('replace')
escape = ''

def csi(params, op):
    global row, col
    if params.startswith(('?', '>', '<', '=')) or op == 'm':
        return
    values = [int(x or 0) for x in params.split(';')]
    n = values[0] or 1
    if op in 'Hf':
        row, col = n - 1, (values[1] or 1) - 1 if len(values) > 1 else 0
    elif op == 'G': col = n - 1
    elif op == 'A': row -= n
    elif op == 'B': row += n
    elif op == 'C': col += n
    elif op == 'D': col -= n
    elif op in 'JK':
        mode = values[0]
        for y in range(32) if op == 'J' else [row]:
            for x in range(120):
                if (mode == 2 or (mode == 0 and (y,x) >= (row,col))
                              or (mode == 1 and (y,x) <= (row,col))):
                    grid[y][x] = ' '
    row, col = max(0, min(31, row)), max(0, min(119, col))

def feed(data):
    global row, col, escape
    for ch in decoder.decode(data):
        if escape:
            escape += ch
            if escape == '\x1b[':
                continue
            if len(escape) == 2 or '@' <= ch <= '~':
                if escape.startswith('\x1b['):
                    csi(escape[2:-1], ch)
                escape = ''
        elif ch == '\x1b': escape = ch
        elif ch == '\r': col = 0
        elif ch == '\n': row = min(31, row + 1)
        elif ch == '\x08': col = max(0, col - 1)
        elif ch.isprintable():
            grid[row][col] = ch
            col = min(119, col + 1)

def screen():
    return '\n'.join(''.join(r).rstrip() for r in grid)

pid, fd = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 32, 120, 0, 0))
    exe = sys.argv[1]
    os.execv(exe, [exe, 'agent', 'probe', '+wtui', '+simple', '+keep', '--no-prefix'])

deadline = time.monotonic() + 20

def pump(expected):
    left = deadline - time.monotonic()
    if left <= 0:
        raise TimeoutError(expected + '\n' + screen())
    if select.select([fd], [], [], min(left, 0.1))[0]:
        try:
            data = os.read(fd, 8192)
        except OSError as e:
            if e.errno != errno.EIO: raise
            data = b''
        if not data and expected:
            raise AssertionError('exited before ' + expected + '\n' + screen())
        feed(data)

def notice(key, expected):
    os.write(fd, key)
    while expected not in screen().split('\n')[30]:
        pump(expected)

try:
    while 'borrowed' not in screen():
        pump('borrowed')
    notice(b'\x18', 'Selection mode: remove disabled; choose a worktree or press Esc')
    notice(b'\x1b[23~', 'Selection mode: full overview unavailable during agent selection')
    notice(b'\x05', 'Selection mode: press Enter to launch in the highlighted worktree')
    assert not Path(sys.argv[2]).exists(), 'premature launch'
    assert (Path(sys.argv[3]) / '.git').exists(), 'worktree removed'
    os.write(fd, b'\r')
    while True:
        done, status = os.waitpid(pid, os.WNOHANG)
        if done:
            pid = None
            assert status == 0, (status, screen())
            break
        pump('')
finally:
    if pid:
        try: os.kill(pid, signal.SIGKILL)
        except ProcessLookupError: pass
        os.waitpid(pid, 0)
    os.close(fd)
"#;
    let out = Command::new("python3")
        .current_dir(&repo)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("VIBE_SETTINGS", settings)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("VWT_CONFIG_PATH", home.join("missing.toml"))
        .env("TERM", "xterm-256color")
        .args(["-I", "-c", driver, env!("CARGO_BIN_EXE_vibe")])
        .arg(&sentinel_path)
        .arg(&wt_borrowed)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        fs::read_to_string(&sentinel_path).unwrap().trim(),
        wt_borrowed.canonicalize().unwrap().to_str().unwrap()
    );
}

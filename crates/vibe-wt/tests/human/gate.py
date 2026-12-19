"""Capture Linux PTY bytes without newline conversion or text decoding."""
import ast, errno, os, pty, shutil, socket, subprocess, sys, termios, tty
from pathlib import Path

root = Path('/tmp/vwt-golden-01ef769bc')
exe = Path(sys.argv[1]).absolute()
env = dict(PATH=os.environ['PATH'], HOME=str(root), TZ='UTC', LC_ALL='C',
           TERM='xterm-256color', GIT_CONFIG_NOSYSTEM='1')
for who in ('AUTHOR', 'COMMITTER'):
    for key, value in [('NAME','Alex'), ('EMAIL','a@example.org'), ('DATE','2020-01-01T00:00:00Z')]:
        env[f'GIT_{who}_{key}'] = value


def run(cmd, mode):
    masters, slaves = zip(pty.openpty(), pty.openpty())
    for fd in slaves:
        tty.setraw(fd)
        termios.tcsetwinsize(fd, (24,80))
    out, err = [subprocess.PIPE if name in mode.split("--")[0] else fd for name, fd in zip('oe', slaves)]
    args = [exe] + [x for x in mode.split() if x.startswith('--')] + cmd.split()
    r = subprocess.run(args, cwd=root / ".git" / "outside" if cmd == "doctor" and mode != "TTY" else root, env={**env, **({'NO_COLOR':'1'} if mode=='NC' else {})},
                       stdin=subprocess.DEVNULL, stdout=out, stderr=err, timeout=10)
    for fd in slaves:
        os.close(fd)
    streams = [r.stdout, r.stderr]
    for i, fd in enumerate(masters):
        if streams[i] is None:
            streams[i] = b''
            try:
                while chunk := os.read(fd, 8192):
                    streams[i] += chunk
            except OSError as e:
                if e.errno != errno.EIO:
                    raise
        os.close(fd)
    return (r.returncode, *streams)


commands = '|status|list|df|log|shelf list|hooks status|prune --dry-run|prune --dry-run --branches|remove missing --dry-run|merge missing|undo 9999|doctor|trash list|trash status|changelist list'.split('|')
lock = socket.socket(socket.AF_UNIX)
lock.bind('\0vwt-golden-01ef769bc')
root.mkdir(mode=0o700)
try:
    for args in ('init -q -b main', 'commit -qm initial --allow-empty'):
        subprocess.run(['git', *args.split()], env=env, cwd=root, check=True)
    # Doctor probes host devices and tools. Exercise its deterministic discovery error.
    (root / ".git" / "outside").mkdir()
    (root / ".git" / "outside" / ".git").write_text("gitdir: absent\n")
    cases = [(c,m) for c in commands for m in ['oe','o','e','--plain','NC','--quiet','--json']]
    cases.append(('status','--json --quiet'))
    path = Path(__file__).with_name("legacy.golden")
    record = "--record" in sys.argv
    expected = {} if record else ast.literal_eval(path.read_text())
    for cmd, mode in cases:
        actual = run(cmd, mode)
        key = (cmd, mode)
        if record:
            expected[key] = actual
        assert actual == expected[key], (key, actual, expected[key])
    if not record:
        env["LC_ALL"] = "C.UTF-8"
        for cmd, marker in [("status", b"Git operation:"), ("list", b"BRANCH"),
                            ("df", b"TOTAL"), ("log", b"AUTHOR"),
                            ("doctor", b"Found 0 leaks."),
                            ("hooks status", b"No active hooks."),
                            ("shelf list", b"No shelves or Git stashes."),
                            ("agent --help", b"+wt=<name>"),
                            ("move", b"vwt relocate"), ("moove", b"Unknown worktree command"),
                            ("undo 9999", b"vwt error:")]:
            status, out, err = run(cmd, "TTY")
            assert marker in out + err, (cmd, status, out, err)
            assert b"spec://" not in out + err and b"PROP-" not in out + err
        env["TERM"] = "dumb"
        status, out, err = run("status", "TTY")
        assert status == 0 and b"\x1b" not in out + err and b"Git operation:" in out
    if record:
        path.write_text("{\n" + "".join(f"{k!r}: {v!r},\n" for k,v in expected.items()) + "}\n")
finally:
    shutil.rmtree(root)

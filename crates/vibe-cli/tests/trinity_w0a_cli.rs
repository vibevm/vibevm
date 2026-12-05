use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use vibe_lifecycle::process::is_valid_run_id;
use vibe_test_support::UserScratch;

const VIBE: &str = env!("CARGO_BIN_EXE_vibe");

fn command(program: &str, user: &UserScratch, project: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(project)
        .env("VIBE_SETTINGS", &user.settings)
        .env("VIBE_OFFLINE", "1")
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_UNATTENDED")
        .env_remove("VIBEVM_INSTALL_ROOT")
        .env("NO_COLOR", "1");
    cmd
}

type Inventory = BTreeMap<PathBuf, Option<Vec<u8>>>;

fn inventory(project: &Path) -> Inventory {
    let mut entries = BTreeMap::new();
    let mut dirs = vec![project.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let key = path.strip_prefix(project).unwrap().to_owned();
            let kind = entry.file_type().unwrap(); // Do not follow symlinks.
            let bytes = if kind.is_dir() {
                dirs.push(path);
                None
            } else {
                assert!(kind.is_file(), "unexpected file type: {path:?}");
                Some(fs::read(path).unwrap())
            };
            entries.insert(key, bytes);
        }
    }
    entries
}

fn assert_no_product_change(project: &Path, before: &Inventory) {
    let mut after = inventory(project);
    let mut new_runs = 0;
    after.retain(|path, bytes| {
        if before.contains_key(path) {
            return true;
        }
        if path == Path::new(".vibe") || path == Path::new(".vibe/lifecycle") {
            return bytes.is_some(); // Subtract only real directories.
        }
        if path == Path::new(".vibe/lifecycle.lock") {
            return bytes.as_deref() != Some(&[]);
        }
        if path.parent() == Some(Path::new(".vibe/lifecycle"))
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_valid_run_id)
            && bytes.is_none()
        {
            new_runs += 1;
            return false; // Any entries *inside* the run stay in the comparison.
        }
        true
    });
    assert!(new_runs <= 1, "created {new_runs} run directories");
    assert_eq!(&after, before);
}

fn assert_refusal(diagnostic: &str, force: bool) {
    let rerun = if force {
        "vibe reinstall --force --assume-yes"
    } else {
        "vibe reinstall --assume-yes"
    };
    for expected in ["confirmation_required", rerun, "--yes", "--unattended"] {
        assert!(
            diagnostic.contains(expected),
            "missing {expected}: {diagnostic}"
        );
    }
}

#[cfg(unix)]
fn refuse_with_terminal_output(project: &Path, user: &UserScratch) {
    // wait(), unlike communicate(), leaves the writer open. Keep the slave
    // open in the parent until exit, then drain the short diagnostic to EOF.
    let script = r#"
import errno, os, pty, subprocess, sys
master, slave = pty.openpty()
with subprocess.Popen([sys.argv[1], 'reinstall'], stdin=subprocess.PIPE,
                      stdout=slave, stderr=slave, start_new_session=True) as child:
    try:
        status = child.wait(timeout=10)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait()
        raise
os.close(slave)
while True:
    try:
        chunk = os.read(master, 8192)
    except OSError as err:
        if err.errno == errno.EIO:
            break
        raise
    if not chunk:
        break
    sys.stdout.buffer.write(chunk)
os.close(master)
if status <= 0:
    sys.exit(f'expected a refusal, got status {status}')
"#;
    let before = inventory(project);
    let out = command("python3", user, project)
        .env("TERM", "xterm")
        .args(["-I", "-c", script, VIBE])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_refusal(&String::from_utf8_lossy(&out.stdout), false);
    assert_no_product_change(project, &before);
}

#[test]
fn reinstall_requires_terminal_stdin_for_prompt() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let init = command(VIBE, &user, root)
        .args([
            "init",
            "--type",
            "project",
            "--name",
            "consumer",
            "--no-registry",
            "--unattended",
        ])
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");

    #[cfg(unix)]
    refuse_with_terminal_output(root, &user);

    for force in [false, true] {
        let before = inventory(root);
        let mut cmd = command(VIBE, &user, root);
        cmd.arg("reinstall").stdin(Stdio::piped());
        if force {
            cmd.arg("--force");
        }
        let out = cmd.output().unwrap();
        assert!(!out.status.success(), "{out:?}");
        let diagnostic = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_refusal(&diagnostic, force);
        assert_no_product_change(root, &before);
    }
    for bypass in ["--yes", "--assume-yes", "--unattended", "--json"] {
        let out = command(VIBE, &user, root)
            .args(["reinstall", bypass])
            .stdin(Stdio::piped())
            .output()
            .unwrap();
        assert!(out.status.success(), "{bypass}: {out:?}");
    }
}

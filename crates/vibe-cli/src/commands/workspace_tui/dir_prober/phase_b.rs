//! Bounded status probe; no terminal input, network fetch, or optional index writes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
pub(super) const CAP: usize = 256 * 1024;
pub(super) type Status = (usize, Option<(u64, u64)>);
pub(super) fn status(path: &Path, live: impl Fn() -> bool) -> Option<Status> {
    let mut cmd = Command::new("git");
    cmd.current_dir(path).args([
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "--ignore-submodules=all",
    ]);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1");
    let bytes = bounded(cmd, Duration::from_secs(2), CAP, live)?;
    let mut dirty = 0;
    let mut ab = None;
    let mut skip = false;
    for rec in bytes.split(|&v| v == 0) {
        if skip {
            skip = false;
            continue;
        }
        if let Some(s) = rec
            .strip_prefix(b"# branch.ab +")
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|s| s.split_once(" -"))
        {
            ab = s.0.parse().ok().zip(s.1.parse().ok())
        } else if let Some(c) = rec.first()
            && *c != b'#'
        {
            dirty += 1;
            skip = *c == b'2'
        }
    }
    Some((dirty, ab))
}
pub(super) fn bounded(
    mut cmd: Command,
    timeout: Duration,
    cap: usize,
    live: impl Fn() -> bool,
) -> Option<Vec<u8>> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let ok = stdout.take(cap as u64 + 1).read_to_end(&mut buf).is_ok() && buf.len() <= cap;
        let _ = tx.send(ok.then_some(buf));
    });
    let end = Instant::now() + timeout;
    let mut bytes = None;
    loop {
        if Instant::now() >= end || !live() {
            break;
        }
        if bytes.is_none() {
            match rx.try_recv() {
                Ok(Some(b)) => bytes = Some(b),
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => break,
                _ => {}
            }
        }
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => return None,
            Ok(Some(_)) if bytes.is_some() => return bytes,
            Err(_) => break,
            _ => {}
        }
        thread::sleep(Duration::from_millis(8));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

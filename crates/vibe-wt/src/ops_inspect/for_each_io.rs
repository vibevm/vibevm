//! Drain both streams before sending the worktree payload.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::ForEachEntryResult;
use crate::{WorktreeInfo, WtError, WtResult};
use std::{
    io::{self, Read, Write},
    process::{Command, ExitStatus, Stdio},
    thread,
};

pub(super) const FOR_EACH_CAPTURE_LIMIT_BYTES: usize = 256 * 1024;
type Stream = (Option<String>, bool);
fn drain(pipe: Option<impl Read>) -> io::Result<Stream> {
    let Some(mut pipe) = pipe else {
        return Ok((None, false));
    };
    let cap = FOR_EACH_CAPTURE_LIMIT_BYTES;
    let mut buf = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let n = match pipe.read(&mut chunk) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            r => r?,
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n.min(cap + 4 - buf.len())]);
    }
    let mut truncated = buf.len() > cap;
    let mut slice = &buf[..buf.len().min(cap)];
    if truncated
        && let Err(e) = std::str::from_utf8(slice)
        && e.error_len().is_none()
    {
        slice = &slice[..e.valid_up_to()]
    }
    let mut decoded = String::from_utf8_lossy(slice).into_owned();
    if decoded.len() > cap {
        truncated = true;
        let mut cut = cap;
        while !decoded.is_char_boundary(cut) {
            cut -= 1
        }
        decoded.truncate(cut);
    }
    Ok((Some(decoded), truncated))
}
fn communicate(
    mut cmd: Command,
    encoded: &[u8],
    capture: bool,
) -> io::Result<(ExitStatus, Stream, Stream)> {
    if capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    thread::scope(|s| {
        let out = stdout.map(|p| s.spawn(move || drain(Some(p))));
        let err = stderr.map(|p| s.spawn(move || drain(Some(p))));
        if let Some(mut input) = stdin {
            let _ = input.write_all(encoded);
        }
        let status = child.wait()?;
        let collect =
            |reader: Option<thread::ScopedJoinHandle<'_, io::Result<Stream>>>| match reader {
                Some(r) => r
                    .join()
                    .map_err(|_| io::Error::other("capture reader panicked"))?,
                None => Ok((None, false)),
            };
        Ok((status, collect(out)?, collect(err)?))
    })
}
pub(super) fn execute(
    cmd: Command,
    wt: WorktreeInfo,
    encoded: &[u8],
    capture: bool,
) -> WtResult<ForEachEntryResult> {
    let (status, (stdout, stdout_truncated), (stderr, stderr_truncated)) =
        communicate(cmd, encoded, capture).map_err(|e| WtError::io(&wt.path, e))?;
    Ok(ForEachEntryResult {
        worktree_path: wt.path,
        branch: wt.branch,
        exit_code: status.code(),
        success: status.success(),
        stdout,
        stderr,
        stdout_truncated,
        stderr_truncated,
    })
}
#[cfg(test)]
#[test]
fn capture_helper_enforces_decoded_cap_on_invalid_bytes_and_drains_before_large_stdin() {
    let (text, truncated) = drain(Some(&vec![0xff; 100_000][..])).unwrap();
    assert!(truncated);
    assert_eq!(text.unwrap().len(), 262_143);
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        let mut cmd = Command::new("python3");
        cmd.stdin(Stdio::piped()).args(["-c","import sys; sys.stderr.buffer.write(b'E'*524288); sys.stderr.buffer.flush(); assert len(sys.stdin.buffer.read())==524288"]);
        tx.send(communicate(cmd, &vec![0; 512 * 1024], true))
            .unwrap();
    });
    let (status, _, (err, cut)) = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap()
        .unwrap();
    worker.join().unwrap();
    assert!(status.success() && cut);
    assert_eq!(err.unwrap().len(), FOR_EACH_CAPTURE_LIMIT_BYTES);
}

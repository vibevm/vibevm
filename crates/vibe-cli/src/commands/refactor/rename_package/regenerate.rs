//! Regeneration is a separate install invocation, not part of authored-file publication.
use serde::Serialize;
use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
};

const RECOVERY: &str = "inspect install diagnostics and generated state; fix the cause, then run vibe install explicitly";
const LIMIT: usize = 8192;

#[derive(Serialize)]
pub(super) struct InstallOutcome {
    pub(super) ran: bool,
    pub(super) exit_code: Option<i32>,
    pub(super) args: Vec<String>,
    pub(super) state: String,
    pub(super) error: Option<String>,
    pub(super) next_action: Option<String>,
}

pub(super) fn skipped(next_action: Option<String>) -> InstallOutcome {
    InstallOutcome {
        ran: false,
        exit_code: None,
        args: Vec::new(),
        state: "skipped".into(),
        error: None,
        next_action,
    }
}

fn unsuccessful(
    args: Vec<String>,
    ran: bool,
    exit_code: Option<i32>,
    message: String,
) -> InstallOutcome {
    let state = if !ran {
        "not-started"
    } else if exit_code.is_some() {
        "failed"
    } else {
        "unknown"
    };
    InstallOutcome {
        ran,
        exit_code,
        args,
        state: state.into(),
        error: Some(message),
        next_action: Some(RECOVERY.into()),
    }
}

/// Drain a stream to EOF so the child cannot block on a full pipe, keeping only its tail.
fn tail(mut reader: impl Read) -> io::Result<Vec<u8>> {
    let mut kept = Vec::with_capacity(LIMIT);
    let mut chunk = [0; LIMIT];
    loop {
        let n = match reader.read(&mut chunk) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if n == 0 {
            return Ok(kept);
        }
        kept.drain(..(kept.len() + n).saturating_sub(LIMIT));
        kept.extend_from_slice(&chunk[..n]);
    }
}

struct Observed {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}
fn observe(mut child: Child) -> io::Result<Observed> {
    let streams = match (child.stdout.take(), child.stderr.take()) {
        (Some(out), Some(err)) => std::thread::scope(|scope| -> io::Result<_> {
            let out = std::thread::Builder::new().spawn_scoped(scope, move || tail(out))?;
            let err = tail(err);
            let out = out
                .join()
                .map_err(|_| io::Error::other("install stdout reader panicked"))??;
            Ok((out, err?))
        }),
        _ => Ok((vec![], vec![])),
    };
    let status = child.wait()?;
    let (stdout, stderr) = streams?;
    Ok(Observed {
        status,
        stdout,
        stderr,
    })
}

fn classify<T>(
    args: Vec<String>,
    spawned: io::Result<T>,
    wait: impl FnOnce(T) -> io::Result<Observed>,
) -> InstallOutcome {
    let child = match spawned {
        Ok(c) => c,
        Err(e) => return unsuccessful(args, false, None, format!("starting vibe install: {e}")),
    };
    let output = match wait(child) {
        Ok(o) => o,
        Err(e) => return unsuccessful(args, true, None, format!("observing vibe install: {e}")),
    };
    let code = output.status.code();
    if output.status.success() {
        return InstallOutcome {
            ran: true,
            exit_code: code,
            args,
            state: "succeeded".into(),
            error: None,
            next_action: None,
        };
    }
    let mut message = format!("vibe install: {}", output.status);
    for (name, bytes) in [("stdout", output.stdout), ("stderr", output.stderr)] {
        if !bytes.is_empty() {
            message.push_str(&format!("\n{name}: {}", String::from_utf8_lossy(&bytes)));
        }
    }
    unsuccessful(args, true, code, message)
}

pub(super) fn run_install(root: &Path, offline: bool, capture: bool) -> InstallOutcome {
    let mut args = vec!["install".into(), "--assume-yes".into()];
    if offline {
        args.push("--offline".into());
    }
    let executable = match std::env::current_exe() {
        Ok(path) => path,
        Err(e) => return unsuccessful(args, false, None, format!("locating vibe executable: {e}")),
    };
    let mut cmd = Command::new(executable);
    cmd.args(&args).current_dir(root);
    if capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    classify(args, cmd.spawn(), observe)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spawn_failure_is_not_started() {
        let r = classify(
            Vec::new(),
            Err::<(), _>(io::Error::other("spawn failed")),
            |_| panic!("no child"),
        );
        assert_eq!(r.state, "not-started");
        assert!(!r.ran);
        assert_eq!(r.exit_code, None);
        assert!(r.error.unwrap().contains("spawn failed"));
        assert_eq!(r.next_action.as_deref(), Some(RECOVERY));
    }
    #[test]
    fn wait_failure_leaves_outcome_unknown() {
        let r = classify(Vec::new(), Ok(()), |_| Err(io::Error::other("wait failed")));
        assert_eq!(r.state, "unknown");
        assert!(r.ran);
        assert_eq!(r.exit_code, None);
        assert!(r.error.unwrap().contains("wait failed"));
        assert_eq!(r.next_action.as_deref(), Some(RECOVERY));
    }
    #[test]
    fn diagnostics_keep_only_the_final_window() {
        let bytes = [vec![b'a'; LIMIT + 1], vec![b'b'; 3]].concat();
        assert_eq!(
            tail(bytes.as_slice()).unwrap(),
            bytes[bytes.len() - LIMIT..]
        );
    }
}

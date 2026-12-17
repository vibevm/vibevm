//! Bounded non-interactive Git transport.
//! ```
//! use vibe_wt::git::remote_exec::RemoteExecOptions;
//! ```
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{
    GitCommandOutput, INHERITED_GIT_PATH_VARS,
    audit::{self, AuditEntry, CommandAuditLog},
};
use crate::{WtError, WtResult};
use std::{
    ffi::OsString,
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// Network deadline, cancellation and environment overrides.
/// ```
/// assert_eq!(vibe_wt::git::remote_exec::RemoteExecOptions::default().timeout.as_secs(),120);
/// ```
#[derive(Clone, Debug)]
pub struct RemoteExecOptions {
    /// Whole command deadline.
    pub timeout: Duration,
    /// SSH connection timeout (at least one second).
    pub connect_timeout_secs: u64,
    /// Cooperative cancellation flag.
    pub cancel: Option<Arc<AtomicBool>>,
    /// Overrides applied before enforcing non-interactive settings.
    pub extra_env: Vec<(String, OsString)>,
}
impl Default for RemoteExecOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(120),
            connect_timeout_secs: 15,
            cancel: None,
            extra_env: vec![],
        }
    }
}
/// Insert first-wins SSH options after the (possibly quoted) executable.
/// ```
/// use vibe_wt::git::remote_exec::build_non_interactive_ssh_command as ssh;
/// assert_eq!(ssh(None,0),"ssh -o BatchMode=yes -o ConnectTimeout=1");
/// ```
pub fn build_non_interactive_ssh_command(
    base_ssh: Option<&str>,
    connect_timeout_secs: u64,
) -> String {
    let base = base_ssh
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("ssh");
    fn word_end(base: &str) -> usize {
        let mut quote = None;
        let mut escaped = false;
        base.find(|c: char| {
            if escaped {
                escaped = false;
            } else if c == '\\' && quote != Some('\'') {
                escaped = true;
            } else if quote == Some(c) {
                quote = None;
            } else if quote.is_none() {
                if matches!(c, '\'' | '"') {
                    quote = Some(c);
                } else {
                    return c.is_whitespace();
                }
            }
            false
        })
        .unwrap_or(base.len())
    }
    let end = word_end(base);
    let (exe, rest) = base.split_at(end);
    let timeout = format!("ConnectTimeout={}", connect_timeout_secs.max(1));
    let mut result = format!("{exe} -o BatchMode=yes -o {timeout}");
    let mut remaining = rest.trim_start();
    let mut words = std::iter::from_fn(|| {
        if remaining.is_empty() {
            return None;
        }
        let (word, next) = remaining.split_at(word_end(remaining));
        remaining = next.trim_start();
        Some(word)
    })
    .peekable();
    while let Some(word) = words.next() {
        let paired = word == "-o";
        let option = if paired {
            words.peek().copied()
        } else {
            word.strip_prefix("-o")
        };
        if option.is_some_and(|o| {
            o.eq_ignore_ascii_case("BatchMode=yes") || o.eq_ignore_ascii_case(&timeout)
        }) {
            if paired {
                words.next();
            }
            continue;
        }
        result.push(' ');
        result.push_str(word);
    }
    result
}
fn terminate(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}
fn drain(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<std::io::Result<Vec<u8>>> {
    let (send, recv) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = send.send(pipe.read_to_end(&mut buf).map(|_| buf));
    });
    recv
}
/// Run a transport without a terminal, returning Git's status and captured streams.
/// ```
/// use vibe_wt::git::remote_exec::run_git_remote;
/// assert!(run_git_remote(std::path::Path::new("."), &["--version"], &Default::default(),None).unwrap().success);
/// ```
pub fn run_git_remote(
    cwd: &Path,
    args: &[&str],
    opts: &RemoteExecOptions,
    audit: Option<&CommandAuditLog>,
) -> WtResult<GitCommandOutput> {
    if audit::is_preview() {
        return Err(WtError::SafetyGate {
            gate: "preview-no-network".into(),
            path: cwd.to_path_buf(),
            reason: "network git command refused inside read-only preview".into(),
        });
    }
    let start = Instant::now();
    let result = execute(cwd, args, opts, start);
    if let Some(log) = audit {
        let _ = log.record(&AuditEntry::new(
            cwd.display().to_string(),
            args,
            result.as_ref().ok().and_then(|o| o.status_code),
            start.elapsed().as_millis(),
            matches!(result, Err(WtError::GitTimeout { .. })),
        ));
    }
    result
}
#[specmark::spec(
    deviates = "spec://org.vibevm.ai-native/rust-ai-native-lang/guide#bans-and-escape-hatches",
    reason = "The Git transport boundary must honor inherited GIT_SSH_COMMAND before core.sshCommand and enforce non-interactive options on it."
)]
fn execute(
    cwd: &Path,
    args: &[&str],
    opts: &RemoteExecOptions,
    start: Instant,
) -> WtResult<GitCommandOutput> {
    let mut cmd = Command::new("git");
    cmd.current_dir(cwd)
        .args(args)
        .envs(opts.extra_env.iter().map(|(k, v)| (k, v)));
    for var in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    let base = opts
        .extra_env
        .iter()
        .rev()
        .find(|(k, _)| k == "GIT_SSH_COMMAND")
        .map(|(_, v)| v.to_string_lossy().into_owned())
        .or_else(|| std::env::var("GIT_SSH_COMMAND").ok());
    let base = match base {
        Some(s) => Some(s),
        None => {
            let out = super::run_git(cwd, &["config", "--get", "core.sshCommand"], &[], None)?;
            out.success.then(|| out.stdout_trimmed())
        }
    };
    cmd.env(
        "GIT_SSH_COMMAND",
        build_non_interactive_ssh_command(base.as_deref(), opts.connect_timeout_secs),
    )
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_ASKPASS", "")
    .env("SSH_ASKPASS_REQUIRE", "never")
    .env("SSH_ASKPASS", "")
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let check = || {
        if opts
            .cancel
            .as_ref()
            .is_some_and(|v| v.load(Ordering::Acquire))
        {
            return Err(WtError::SafetyGate {
                gate: "remote-cancelled".into(),
                path: cwd.to_owned(),
                reason: "remote operation cancelled".into(),
            });
        }
        if start.elapsed() > opts.timeout {
            return Err(WtError::GitTimeout {
                args: args.join(" "),
                timeout_secs: opts.timeout.as_secs().max(1),
            });
        }
        Ok(())
    };
    check()?;
    let io = |e| WtError::io(cwd, e);
    let mut child = cmd.spawn().map_err(io)?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        terminate(&mut child);
        return Err(io(std::io::Error::other("missing Git output pipes")));
    };
    let stdout = drain(out);
    let stderr = drain(err);
    let status = loop {
        match check().and_then(|_| child.try_wait().map_err(io)) {
            Ok(Some(s)) => break s,
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                terminate(&mut child);
                let _ = stdout.recv_timeout(Duration::from_millis(250));
                let _ = stderr.recv_timeout(Duration::from_millis(250));
                return Err(e);
            }
        }
    };
    let until = Instant::now() + Duration::from_millis(400);
    let mut receive = |rx: mpsc::Receiver<std::io::Result<Vec<u8>>>| {
        rx.recv_timeout(until.saturating_duration_since(Instant::now()))
            .or_else(|_| {
                terminate(&mut child);
                rx.recv_timeout(Duration::from_millis(100))
            })
            .map_err(|e| io(std::io::Error::other(e)))?
            .map_err(io)
    };
    Ok(GitCommandOutput {
        status_code: status.code(),
        success: status.success(),
        stdout: receive(stdout)?,
        stderr: receive(stderr)?,
    })
}

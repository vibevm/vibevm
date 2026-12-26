#![deny(unsafe_code)]
//! Local and future host executors share this interface. Requests intentionally lack Debug.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A03-launch-seam#executor");
use crate::HostId;
use std::{
    collections::BTreeMap,
    io::{self, Cursor, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
};
pub enum PromptChannel {
    None,
    Argument { flag: Option<String>, text: String },
    Stdin(Vec<u8>),
}
pub enum StdioMode {
    Pipes,
    Inherit,
    Null,
    Pty {
        rows: u16,
        cols: u16,
        encoding: String,
    },
}
pub enum EnvPolicy {
    Clear,
    AllowList(Vec<String>),
}
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub policy: EnvPolicy,
    pub cwd: PathBuf,
    pub launch_token: String,
    pub host_target: HostId,
    pub prompt: PromptChannel,
    pub stdio: StdioMode,
}
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("unsupported execution target or stream mode")]
    Unsupported,
    #[error("invalid launch identity or environment")]
    Invalid,
    #[error(transparent)]
    Io(#[from] io::Error),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessExit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}
pub type Output = Box<dyn Read + Send>;
pub type Input = Box<dyn Write + Send>;
pub trait ProcessExecutor: Send + Sync {
    fn spawn(&self, request: LaunchSpec) -> Result<Box<dyn ProcessHandle>, LaunchError>;
}
pub trait ProcessHandle: Send {
    fn pid(&self) -> Option<u32>;
    fn launch_token(&self) -> &str;
    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>>;
    fn wait(&mut self) -> io::Result<ProcessExit>;
    fn terminate(&mut self) -> io::Result<()>;
    fn kill(&mut self) -> io::Result<()>;
    fn take_stdout(&mut self) -> Option<Output>;
    fn take_stderr(&mut self) -> Option<Output>;
    fn take_stdin(&mut self) -> Option<Input>;
    fn resize(&mut self, _rows: u16, _cols: u16) -> Result<(), LaunchError> {
        Err(LaunchError::Unsupported)
    }
    fn alive(&mut self) -> io::Result<bool> {
        Ok(self.try_wait()?.is_none())
    }
}
pub struct LocalProcessExecutor;
struct Local {
    child: Child,
    token: String,
    delivery: Option<std::thread::JoinHandle<io::Result<()>>>,
}
impl ProcessExecutor for LocalProcessExecutor {
    fn spawn(&self, s: LaunchSpec) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        if s.host_target.0 != "local"
            || matches!(s.stdio, StdioMode::Pty { .. })
            || matches!(s.prompt, PromptChannel::Stdin(_)) && !matches!(s.stdio, StdioMode::Pipes)
        {
            return Err(LaunchError::Unsupported);
        }
        if s.launch_token.is_empty()
            || s.program.is_empty()
            || s.env
                .keys()
                .any(|k| k.is_empty() || k.contains(['=', '\0']))
        {
            return Err(LaunchError::Invalid);
        }
        let mut cmd = Command::new(s.program);
        cmd.args(s.args).current_dir(s.cwd).env_clear();
        if let EnvPolicy::AllowList(keys) = s.policy {
            for key in keys {
                if let Some(value) = std::env::var_os(&key) {
                    cmd.env(key, value);
                }
            }
        }
        cmd.envs(s.env)
            .env("VIBE_AGENT_LAUNCH_TOKEN", &s.launch_token)
            .env("VIBE_AGENT_LAUNCH", &s.launch_token);
        let stream = || match s.stdio {
            StdioMode::Pipes => Stdio::piped(),
            StdioMode::Inherit => Stdio::inherit(),
            _ => Stdio::null(),
        };
        cmd.stdin(stream()).stdout(stream()).stderr(stream());
        if let PromptChannel::Argument { flag, text } = &s.prompt {
            cmd.args(flag).arg(text);
        }
        let mut child = cmd.spawn()?;
        // Write concurrently so a child filling its stdout before reading cannot block spawn.
        let delivery = if let PromptChannel::Stdin(bytes) = s.prompt {
            let mut stdin = child.stdin.take().expect("piped stdin");
            match std::thread::Builder::new().spawn(move || stdin.write_all(&bytes)) {
                Ok(h) => Some(h),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e.into());
                }
            }
        } else {
            None
        };
        Ok(Box::new(Local {
            child,
            token: s.launch_token,
            delivery,
        }))
    }
}
impl Local {
    fn result(&mut self, s: std::process::ExitStatus) -> io::Result<ProcessExit> {
        if let Some(h) = self.delivery.take() {
            h.join()
                .map_err(|_| io::Error::other("stdin delivery failed"))??;
        }
        #[cfg(unix)]
        let signal = std::os::unix::process::ExitStatusExt::signal(&s);
        #[cfg(not(unix))]
        let signal = None;
        Ok(ProcessExit {
            code: s.code(),
            signal,
        })
    }
}
impl ProcessHandle for Local {
    fn pid(&self) -> Option<u32> {
        Some(self.child.id())
    }
    fn launch_token(&self) -> &str {
        &self.token
    }
    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        self.child.try_wait()?.map(|s| self.result(s)).transpose()
    }
    fn wait(&mut self) -> io::Result<ProcessExit> {
        let s = self.child.wait()?;
        self.result(s)
    }
    fn terminate(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            use nix::{
                sys::signal::{Signal, kill},
                unistd::Pid,
            };
            if self.child.try_wait()?.is_some() {
                return Ok(());
            }
            kill(Pid::from_raw(self.child.id() as i32), Signal::SIGTERM)
                .map_err(|e| io::Error::from_raw_os_error(e as i32))
        }
        #[cfg(not(unix))]
        self.kill()
    }
    fn kill(&mut self) -> io::Result<()> {
        self.child.kill()
    }
    fn take_stdout(&mut self) -> Option<Output> {
        Some(Box::new(self.child.stdout.take()?))
    }
    fn take_stderr(&mut self) -> Option<Output> {
        Some(Box::new(self.child.stderr.take()?))
    }
    fn take_stdin(&mut self) -> Option<Input> {
        Some(Box::new(self.child.stdin.take()?))
    }
}
#[derive(Default)]
pub struct StubProcessExecutor {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub code: i32,
    pub running: bool,
}
struct Stub {
    token: String,
    out: Option<Output>,
    err: Option<Output>,
    input: Option<Input>,
    exit: ProcessExit,
    running: bool,
}
impl ProcessExecutor for StubProcessExecutor {
    fn spawn(&self, s: LaunchSpec) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        Ok(Box::new(Stub {
            token: s.launch_token,
            out: Some(Box::new(Cursor::new(self.stdout.clone()))),
            err: Some(Box::new(Cursor::new(self.stderr.clone()))),
            input: Some(Box::new(io::sink())),
            exit: ProcessExit {
                code: Some(self.code),
                signal: None,
            },
            running: self.running,
        }))
    }
}
impl ProcessHandle for Stub {
    fn pid(&self) -> Option<u32> {
        None
    }
    fn launch_token(&self) -> &str {
        &self.token
    }
    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        Ok((!self.running).then_some(self.exit))
    }
    fn wait(&mut self) -> io::Result<ProcessExit> {
        self.running = false;
        Ok(self.exit)
    }
    fn terminate(&mut self) -> io::Result<()> {
        self.running = false;
        self.exit = ProcessExit {
            signal: Some(15),
            code: None,
        };
        Ok(())
    }
    fn kill(&mut self) -> io::Result<()> {
        self.terminate()?;
        self.exit.signal = Some(9);
        Ok(())
    }
    fn take_stdout(&mut self) -> Option<Output> {
        self.out.take()
    }
    fn take_stderr(&mut self) -> Option<Output> {
        self.err.take()
    }
    fn take_stdin(&mut self) -> Option<Input> {
        self.input.take()
    }
    fn resize(&mut self, _rows: u16, _cols: u16) -> Result<(), LaunchError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;

pub mod terminal;

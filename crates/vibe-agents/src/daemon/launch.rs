#![deny(unsafe_code)]
use super::{Session, unix::Pty};
use crate::launch_seam::*;
use std::{io, os::unix::process::ExitStatusExt, process::ExitStatus};
/// PTY variant of the local launch seam. The host owns the output drain.
pub struct TerminalExecutor {
    pub scrollback: usize,
}
impl TerminalExecutor {
    pub fn open(&self, s: LaunchSpec) -> Result<Pty, LaunchError> {
        let StdioMode::Pty { rows, cols, .. } = s.stdio else {
            return Err(LaunchError::Unsupported);
        };
        if s.host_target.0 != "local" || matches!(s.prompt, PromptChannel::Stdin(_)) {
            return Err(LaunchError::Unsupported);
        }
        if s.launch_token.is_empty()
            || !std::path::Path::new(&s.program).is_absolute()
            || s.env
                .keys()
                .any(|k| k.is_empty() || k.contains(['=', '\0']))
        {
            return Err(LaunchError::Invalid);
        }
        let allow = if let EnvPolicy::AllowList(keys) = s.policy {
            Some(keys)
        } else {
            None
        };
        let mut cmd = super::spawn::PtyCommandSpec {
            program: s.program,
            args: s.args,
            env: s.env.clone(),
            allow,
            cwd: s.cwd,
        }
        .command();
        cmd.env("VIBE_AGENT_LAUNCH_TOKEN", &s.launch_token)
            .env("VIBE_AGENT_LAUNCH", &s.launch_token)
            .env_remove("VIBE_AGENT_PANE");
        if let Some(key) = s.env.get("VIBE_PANE_KEY").filter(|k| !k.is_empty()) {
            cmd.env("VIBE_AGENT_PANE", key);
        }
        for key in [
            "VIBE_TERMINAL_HOST_BIN",
            "VIBE_APP_RESOURCES_PATH",
            "NO_COLOR",
            "APPIMAGE",
            "APPDIR",
            "ARGV0",
            "OWD",
            "APPIMAGE_LIBRARY_PATH",
            "__COMPAT_LAYER",
        ] {
            cmd.env_remove(key);
        }
        if let PromptChannel::Argument { flag, text } = s.prompt {
            cmd.args(flag).arg(text);
        }
        Ok(Pty::configured(
            cmd,
            cols,
            rows,
            self.scrollback,
            None,
            crate::osc7501::terminal_config(),
        )?)
    }
}
struct Handle {
    pty: Pty,
    token: String,
}
impl ProcessExecutor for TerminalExecutor {
    fn spawn(&self, s: LaunchSpec) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        let token = s.launch_token.clone();
        Ok(Box::new(Handle {
            pty: self.open(s)?,
            token,
        }))
    }
}
fn exit(s: ExitStatus) -> ProcessExit {
    ProcessExit {
        code: s.code(),
        signal: s.signal(),
    }
}
impl ProcessHandle for Handle {
    fn pid(&self) -> Option<u32> {
        Some(self.pty.pid())
    }
    fn launch_token(&self) -> &str {
        &self.token
    }
    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        if self.pty.exited()? {
            self.wait().map(Some)
        } else {
            Ok(None)
        }
    }
    fn wait(&mut self) -> io::Result<ProcessExit> {
        self.pty.wait().map(exit)
    }
    fn terminate(&mut self) -> io::Result<()> {
        self.pty.stop().map(|_| ())
    }
    fn kill(&mut self) -> io::Result<()> {
        self.terminate()
    }
    fn take_stdin(&mut self) -> Option<Input> {
        None
    }
    fn take_stdout(&mut self) -> Option<Output> {
        None
    }
    fn take_stderr(&mut self) -> Option<Output> {
        None
    }
    fn resize(&mut self, rows: u16, cols: u16) -> Result<(), LaunchError> {
        Ok(self.pty.resize(cols, rows)?)
    }
}

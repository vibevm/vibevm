#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::ForgeError;
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
/// Injectable read-only forge CLI runner. Never return arbitrary stderr in diagnostics.
/// ```
/// fn installed(_: &dyn vibe_wt::forge::CliTransport) {}
/// ```
pub trait CliTransport: Send + Sync {
    /// Run a provider's fixed program and argv, collecting bounded JSON stdout.
    /// ```
    /// fn check(t:&dyn vibe_wt::forge::CliTransport){let _=t.run("gh", &["--version".into()]);}
    /// ```
    fn run(&self, program: &str, args: &[String]) -> Result<Vec<u8>, ForgeError>;
}
/// Noninteractive standalone runner; embedded callers can omit it when routing policy requires HTTP.
/// ```
/// let _ = vibe_wt::forge::ProcessCli;
/// ```
pub struct ProcessCli;
impl CliTransport for ProcessCli {
    fn run(&self, program: &str, args: &[String]) -> Result<Vec<u8>, ForgeError> {
        Self::run_bounded(program, args, Duration::from_secs(30))
    }
}
impl ProcessCli {
    pub(super) fn run_bounded(
        program: &str,
        args: &[String],
        timeout: Duration,
    ) -> Result<Vec<u8>, ForgeError> {
        if !matches!(program, "gh" | "glab" | "az" | "tea") {
            return Err(ForgeError::Unavailable);
        }
        let read = match args {
            [api, flag, host, path]
                if api == "api" && matches!(flag.as_str(), "--hostname" | "--login") =>
            {
                super::auth::host(host).is_ok()
                    && !path.starts_with('-')
                    && (path.starts_with("repos/")
                        || path.starts_with("/repos/")
                        || path.starts_with("projects/"))
            }
            [repos, pr, show, ..] => {
                program == "az" && repos == "repos" && pr == "pr" && show == "show"
            }
            [flag] => flag == "--version",
            _ => false,
        };
        if !read {
            return Err(ForgeError::Forbidden);
        }
        let mut c = Command::new(program)
            .env_remove("GITHUB_TOKEN")
            .env_remove("GH_TOKEN")
            .env_remove("GH_ENTERPRISE_TOKEN")
            .env_remove("GITHUB_ENTERPRISE_TOKEN")
            .env_remove("GITLAB_TOKEN")
            .env_remove("GITVERSE_TOKEN")
            .env_remove("GITEA_TOKEN")
            .env_remove("AZURE_DEVOPS_EXT_PAT")
            .args(args)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| ForgeError::Unavailable)?;
        let stdout = c.stdout.take().ok_or(ForgeError::Transport)?;
        let reader = std::thread::spawn(move || {
            let mut b = Vec::new();
            stdout.take(1_048_577).read_to_end(&mut b).map(|_| b)
        });
        let start = Instant::now();
        loop {
            if let Ok(Some(status)) = c.try_wait() {
                if !status.success() {
                    return Err(ForgeError::Transport);
                }
                break;
            }
            if start.elapsed() >= timeout {
                let _ = c.kill();
                let _ = c.wait();
                return Err(ForgeError::Transport);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        reader
            .join()
            .ok()
            .and_then(Result::ok)
            .filter(|b| b.len() <= 1_048_576)
            .ok_or(ForgeError::Invalid)
    }
}

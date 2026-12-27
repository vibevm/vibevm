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
        Self::run_bounded(program, args, cli_deadline(program, None))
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

fn host_timeout() -> Option<u64> {
    let root = std::env::var_os("VIBE_SETTINGS")
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
            Some(std::path::PathBuf::from(home).join(".vibe"))
        })?;
    if !root.is_absolute() {
        return None;
    }
    let settings = std::fs::read_to_string(root.join("settings.toml"))
        .ok()?
        .parse::<toml::Table>()
        .ok()?;
    let n = settings
        .get("agents")?
        .get("git")?
        .get("github_cli_timeout")?
        .as_integer()?;
    u64::try_from(n).ok().filter(|n| *n > 0)
}

pub(super) fn cli_deadline(program: &str, preference: Option<u64>) -> Duration {
    let ms = if program == "gh" {
        ["VIBE_GITHUB_CLI_TIMEOUT_MS", "VIBE_GITHUB_CLI_TIMEOUT"]
            .into_iter()
            .find_map(|k| {
                std::env::var(k)
                    .ok()?
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0)
            })
            .or(preference.filter(|n| *n > 0))
            .or_else(host_timeout)
    } else {
        None
    };
    Duration::from_millis(ms.unwrap_or(30_000))
}

#[test]
fn forge_cli_deadline_from_host() {
    if let Ok(expected) = std::env::var("VIBE_TEST_FORGE_MS") {
        assert_eq!(
            cli_deadline("gh", None).as_millis(),
            expected.parse::<u128>().unwrap()
        );
        assert_eq!(cli_deadline("glab", None).as_millis(), 30_000);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (setting, override_ms, expected) in [
        ("", "", 30000),
        ("agents.git.github_cli_timeout=123456", "", 123456),
        ("agents.git.github_cli_timeout=400", "5", 5),
    ] {
        std::fs::write(dir.path().join("settings.toml"), setting).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "forge::cli::forge_cli_deadline_from_host"])
            .env("VIBE_SETTINGS", dir.path())
            .env("VIBE_TEST_FORGE_MS", expected.to_string())
            .env_remove("VIBE_GITHUB_CLI_TIMEOUT")
            .env("VIBE_GITHUB_CLI_TIMEOUT_MS", override_ms)
            .status()
            .unwrap();
        assert!(status.success());
    }
}

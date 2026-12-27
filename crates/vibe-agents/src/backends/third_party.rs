#![deny(unsafe_code)]
use crate::launch_seam::{
    EnvPolicy, LaunchError, LaunchSpec, ProcessExecutor, ProcessHandle, PromptChannel, StdioMode,
};
use std::{collections::BTreeMap, io, path::PathBuf};
use tempfile::TempDir;

pub type Environment = BTreeMap<String, String>;
pub fn scrub(env: &mut Environment, shared: bool) {
    env.retain(|key, _| {
        let key = key.to_ascii_uppercase();
        ![
            "ALLOW_ALL",
            "ALLOWALL",
            "APPROV",
            "YOLO",
            "UNSAFE",
            "PERMISSION",
            "FULL_ACCESS",
            "SANDBOX",
            "BYPASS",
            "DANGEROUS",
        ]
        .iter()
        .any(|k| key.contains(k))
            && !(shared
                && [
                    "CALLER",
                    "SPAWN_TOKEN",
                    "LAUNCH_TOKEN",
                    "SCRATCH",
                    "VISUALS",
                    "CHAT_ID",
                    "SESSION_ID",
                    "WORKTREE",
                    "VIBE_AGENT_LAUNCH",
                    "PWD",
                ]
                .iter()
                .any(|k| key.contains(k)))
    });
}
pub fn private_folder() -> io::Result<TempDir> {
    let mut b = tempfile::Builder::new();
    b.prefix("vibe-private-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        b.permissions(std::fs::Permissions::from_mode(0o700));
    }
    b.tempdir()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sandbox {
    Ask,
    Auto,
    Full,
}
#[derive(Default, Clone, Copy)]
pub struct TeamPolicy {
    pub block_full: bool,
}
impl Sandbox {
    pub fn resolve(self, team: TeamPolicy) -> Self {
        if self == Self::Full && team.block_full {
            Self::Ask
        } else {
            self
        }
    }
    pub fn saved(self) -> Self {
        if self == Self::Full { Self::Ask } else { self }
    }
    pub fn requires_reacquire(self, team: TeamPolicy) -> bool {
        self.resolve(team) != self
    }
    pub fn switch(self, requested: Self) -> Result<(), LaunchError> {
        if requested == self {
            Ok(())
        } else {
            Err(LaunchError::Unsupported)
        }
    }
}
pub type Version = (u16, u16, u16);
pub struct Adapter {
    pub paths: Vec<PathBuf>,
    pub minimum: Version,
    pub mode_floor: Version,
    pub args: Vec<String>,
    pub modes: [Vec<String>; 3],
    pub deletes_sessions: bool,
}
impl Adapter {
    pub fn qwen(paths: Vec<PathBuf>, minimum: Version, mode_floor: Version) -> Self {
        Self {
            paths,
            minimum,
            mode_floor,
            args: vec!["--acp".into()],
            modes: ["off", "auto", "on"].map(|v| vec!["--allow-all".into(), v.into()]),
            deletes_sessions: false,
        }
    }
    pub fn prepare(
        &self,
        mut spec: LaunchSpec,
        version: Version,
        requested: Sandbox,
        policy: TeamPolicy,
        discovery: bool,
    ) -> Result<Prepared, LaunchError> {
        if version < self.minimum {
            return Err(LaunchError::Unsupported);
        }
        let sandbox = if discovery {
            Sandbox::Ask
        } else {
            requested.resolve(policy)
        };
        spec.program = self
            .paths
            .iter()
            .find(|p| p.is_absolute() && p.is_file())
            .and_then(|p| p.to_str())
            .ok_or(LaunchError::Invalid)?
            .into();
        spec.args = self.args.clone();
        if version >= self.mode_floor {
            spec.args.extend(self.modes[sandbox as usize].clone())
        } else if sandbox != Sandbox::Ask {
            return Err(LaunchError::Unsupported);
        }
        spec.policy = EnvPolicy::Clear;
        spec.stdio = StdioMode::Pipes;
        spec.prompt = PromptChannel::None;
        scrub(&mut spec.env, discovery);
        let mut folder = None;
        if discovery && !self.deletes_sessions {
            let dir = private_folder()?;
            spec.cwd = dir.path().into();
            spec.env.retain(|key, _| {
                matches!(
                    key.to_ascii_uppercase().as_str(),
                    "PATH" | "SYSTEMROOT" | "LANG" | "HTTP_PROXY" | "HTTPS_PROXY" | "NO_PROXY"
                )
            });
            for name in [
                "HOME",
                "USERPROFILE",
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
                "XDG_STATE_HOME",
            ] {
                spec.env.insert(
                    name.into(),
                    spec.cwd.to_str().ok_or(LaunchError::Invalid)?.into(),
                );
            }
            folder = Some(dir);
        }
        Ok(Prepared {
            spec,
            sandbox,
            folder,
        })
    }
}
pub struct Prepared {
    spec: LaunchSpec,
    sandbox: Sandbox,
    folder: Option<TempDir>,
}
impl Prepared {
    pub fn spec(&self) -> &LaunchSpec {
        &self.spec
    }
    pub fn sandbox(&self) -> Sandbox {
        self.sandbox
    }
    pub fn spawn(
        self,
        executor: &dyn ProcessExecutor,
        current: TeamPolicy,
    ) -> Result<Running, LaunchError> {
        if self.sandbox.requires_reacquire(current) {
            return Err(LaunchError::Unsupported);
        }
        Ok(Running {
            child: executor.spawn(self.spec)?,
            _folder: self.folder,
        })
    }
}
pub struct Running {
    pub child: Box<dyn ProcessHandle>,
    _folder: Option<TempDir>,
}
impl Drop for Running {
    fn drop(&mut self) {
        if self.child.alive().unwrap_or(true) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
pub fn resume_id(args: &[String]) -> Option<&str> {
    for (i, arg) in args.iter().enumerate() {
        if arg == "--" {
            break;
        }
        let (flag, v) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
        if matches!(flag, "-r" | "--resume" | "--continue" | "--session-id") {
            return v
                .or_else(|| args.get(i + 1).map(String::as_str))
                .filter(|v| !v.is_empty() && !v.starts_with('-'))
                .or_else(|| (flag == "--continue").then_some("latest"));
        }
    }
    None
}

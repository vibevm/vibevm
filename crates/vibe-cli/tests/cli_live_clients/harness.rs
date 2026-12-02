use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use assert_cmd::Command;
use serde_json::Value;
use vibe_test_support::UserScratch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    Claude,
    Codex,
    OpenCode,
    Qwen,
}

impl Client {
    pub fn word(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Qwen => "qwen",
        }
    }
    pub fn override_var(self) -> &'static str {
        match self {
            Self::Claude => "VIBE_LIVE_CLAUDE_BIN",
            Self::Codex => "VIBE_LIVE_CODEX_BIN",
            Self::OpenCode => "VIBE_LIVE_OPENCODE_BIN",
            Self::Qwen => "VIBE_LIVE_QWEN_BIN",
        }
    }
    pub fn skills_relative(self) -> &'static str {
        match self {
            Self::Claude => ".claude/skills",
            Self::Codex => ".agents/skills",
            Self::OpenCode => ".config/opencode/skills",
            Self::Qwen => ".qwen/skills",
        }
    }
}

pub enum Located {
    Skip(String),
    Found(PathBuf),
}

pub fn locate(client: Client) -> Located {
    let var = client.override_var();
    let value = env::var_os(var);
    if value.as_deref() == Some(OsStr::new("skip")) {
        return Located::Skip(format!("{var}=skip"));
    }
    if cfg!(windows) {
        return Located::Skip("the Windows home cannot be isolated: vibe resolves the profile folder, not USERPROFILE".into());
    }
    let word = client.word();
    if let Some(value) = value {
        let path = PathBuf::from(value);
        assert!(
            path.is_absolute() && path.file_stem() == Some(OsStr::new(word)) && is_runnable(&path),
            "{var}={} must be `skip` or an absolute path to an executable file named {word}",
            path.display()
        );
        return Located::Found(path);
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(word))
        .find(|path| is_runnable(path))
        .map(Located::Found)
        .unwrap_or_else(|| Located::Skip("not found".into()))
}

fn is_runnable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub struct IsolatedHome {
    dir: tempfile::TempDir,
}
impl IsolatedHome {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for name in [".claude", ".codex", ".config"] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        Self { dir }
    }
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
    fn set_home(&self, command: &mut Command) {
        command
            .env("HOME", self.path())
            .env("USERPROFILE", self.path())
            .env("XDG_CONFIG_HOME", self.path().join(".config"));
    }
    pub fn client_command(&self, client: Client, bin: &Path) -> Command {
        let mut cmd = Command::new(bin);
        cmd.env_clear().current_dir(self.path());
        self.set_home(&mut cmd);
        match client {
            Client::Claude => {
                cmd.env("CLAUDE_CONFIG_DIR", self.path().join(".claude"));
            }
            Client::Codex => {
                cmd.env("CODEX_HOME", self.path().join(".codex"));
            }
            Client::OpenCode | Client::Qwen => {}
        }
        for var in ["PATH", "TMPDIR", "TEMP", "TMP", "LANG"] {
            if let Some(value) = env::var_os(var) {
                cmd.env(var, value);
            }
        }
        cmd.timeout(Duration::from_secs(120));
        cmd
    }
    pub fn vibe_command(&self, user: &UserScratch, bin_dir: &Path) -> Command {
        let mut cmd = user.vibe();
        self.set_home(&mut cmd);
        let inherited = env::var_os("PATH").unwrap_or_default();
        let path = env::join_paths(
            std::iter::once(bin_dir.to_owned()).chain(env::split_paths(&inherited)),
        )
        .unwrap();
        cmd.env("CODEX_HOME", self.path().join(".codex"))
            .env_remove("CLAUDE_CONFIG_DIR")
            .env("PATH", path)
            .timeout(Duration::from_secs(600));
        cmd
    }
}

pub fn version_token(stdout: &str) -> String {
    stdout
        .split_whitespace()
        .map(|word| word.strip_prefix('v').unwrap_or(word))
        .find(|word| word.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .unwrap_or("unknown")
        .into()
}

pub fn claude_lists(stdout: &str, plugin: &str) -> bool {
    let prefix = format!("{plugin}@");
    serde_json::from_str::<Vec<Value>>(stdout).is_ok_and(|rows| {
        rows.iter()
            .any(|r| r["id"].as_str().is_some_and(|id| id.starts_with(&prefix)))
    })
}

pub fn codex_lists(stdout: &str, plugin: &str) -> bool {
    let prefix = format!("{plugin}@");
    serde_json::from_str::<Value>(stdout).is_ok_and(|doc| {
        doc["installed"].as_array().is_some_and(|rows| {
            rows.iter().any(|r| {
                r["pluginId"]
                    .as_str()
                    .is_some_and(|id| id.starts_with(&prefix))
                    || r["name"].as_str() == Some(plugin)
            })
        })
    })
}

pub fn summary(word: &str, version: &str, deploy: &str, listed: &str, undeploy: &str) -> String {
    format!("LIVE {word} {version} deploy={deploy} listed={listed} undeploy={undeploy}")
}

pub struct RealHomeSentinel {
    home: PathBuf,
    seen: Vec<(String, bool)>,
}
impl RealHomeSentinel {
    pub fn capture() -> Self {
        let home = PathBuf::from(env::var_os("HOME").expect("HOME must be set to check isolation"));
        let mut seen = Vec::new();
        for path in [
            ".claude/skills/live-skill",
            ".agents/skills/live-skill",
            ".config/opencode/skills/live-skill",
            ".qwen/skills/live-skill",
        ] {
            seen.push((path.into(), fs::symlink_metadata(home.join(path)).is_ok()));
        }
        for path in [
            ".claude/plugins/installed_plugins.json",
            ".codex/config.toml",
            ".config/opencode/opencode.json",
        ] {
            seen.push((
                path.into(),
                fs::read(home.join(path))
                    .is_ok_and(|b| String::from_utf8_lossy(&b).contains("live-plugin")),
            ));
        }
        Self { home, seen }
    }
    pub fn assert_unchanged(&self) {
        for ((path, before), (_, after)) in self.seen.iter().zip(Self::capture().seen) {
            assert!(
                *before == after,
                "isolation breach: {} changed ({before} -> {after}); a live-* entry reached the real home",
                self.home.join(path).display()
            );
        }
    }
}

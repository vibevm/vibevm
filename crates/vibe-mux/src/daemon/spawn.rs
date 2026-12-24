#![deny(unsafe_code)]
use std::{collections::BTreeMap, path::PathBuf, process::Command};
pub struct PtyCommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub allow: Option<Vec<String>>,
    pub cwd: PathBuf,
}
impl PtyCommandSpec {
    pub fn command(self) -> Command {
        let mut cmd = Command::new(self.program);
        cmd.current_dir(self.cwd).env_clear().args(self.args);
        if let Some(keys) = self.allow {
            for key in keys {
                if !key.starts_with("VIBE_")
                    && !key.contains(['=', '\0'])
                    && let Some(v) = std::env::var_os(&key)
                {
                    cmd.env(key, v);
                }
            }
        }
        cmd.env("TERM", "xterm-256color")
            .env("LANG", "en_US.UTF-8")
            .envs(&self.env)
            .env("COLORTERM", "truecolor")
            .env("TERM_PROGRAM", "vibe")
            .env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"))
            .env("FORCE_HYPERLINK", "1");
        cmd
    }
}

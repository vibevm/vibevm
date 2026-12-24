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
            .env("COLORTERM", "truecolor")
            .envs(&self.env)
            .env("TERM_PROGRAM", "vibe")
            .env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"))
            .env("FORCE_HYPERLINK", "1");
        cmd
    }
}

#[derive(Clone, Copy)]
pub struct PaneContext<'a> {
    pub service: &'a str,
    pub pane: &'a str,
}
impl PaneContext<'_> {
    pub fn environment(self) -> BTreeMap<String, String> {
        self.variables(
            std::env::var("VIBE_MUX_DEPTH")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or_default(),
        )
    }
    fn variables(self, depth: u32) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("VIBE_MUX_DEPTH".into(), depth.saturating_add(1).to_string()),
            ("VIBE_MUX_PARENT_ID".into(), self.service.into()),
            ("VIBE_MUX_PANE".into(), self.pane.into()),
            ("TERM".into(), "xterm-256color".into()),
            ("COLORTERM".into(), "truecolor".into()),
        ])
    }
}
#[test]
fn nested_depth() {
    let p = PaneContext {
        service: "outer",
        pane: "one",
    };
    assert_eq!(p.variables(2)["VIBE_MUX_DEPTH"], "3");
    assert_eq!(p.variables(0)["VIBE_MUX_PARENT_ID"], "outer");
}

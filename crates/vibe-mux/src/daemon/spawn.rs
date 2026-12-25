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
                if (!key.starts_with("VIBE_")
                    || matches!(key.as_str(), "VIBE_UI_LANG" | "VIBE_UI_TIER"))
                    && !key.contains(['=', '\0'])
                    && let Some(v) = std::env::var_os(&key)
                {
                    cmd.env(key, v);
                }
            }
        }
        cmd.env("TERM", "xterm-256color").env("LANG", "en_US.UTF-8");
        if self
            .env
            .get("VIBE_UI_TIER")
            .map(String::as_str)
            .map(str::trim)
            .is_none_or(|t| matches!(t, "" | "T3" | "t3" | "3"))
        {
            cmd.env("COLORTERM", "truecolor");
        }
        cmd.envs(&self.env)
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
        self.variables_from(
            std::env::var("VIBE_MUX_DEPTH")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or_default(),
            std::env::var("VIBE_UI_LANG").ok().as_deref(),
            std::env::var("VIBE_UI_TIER").ok().as_deref(),
        )
    }
    #[cfg(test)]
    fn variables(self, depth: u32) -> BTreeMap<String, String> {
        self.variables_from(depth, None, None)
    }
    fn variables_from(
        self,
        depth: u32,
        ui_lang: Option<&str>,
        ui_tier: Option<&str>,
    ) -> BTreeMap<String, String> {
        let mut vars = BTreeMap::from([
            ("VIBE_MUX_DEPTH".into(), depth.saturating_add(1).to_string()),
            ("VIBE_MUX_PARENT_ID".into(), self.service.into()),
            ("VIBE_MUX_PANE".into(), self.pane.into()),
            ("TERM".into(), "xterm-256color".into()),
            ("COLORTERM".into(), "truecolor".into()),
        ]);
        if let Some(lang) = ui_lang.map(str::trim).filter(|s| !s.is_empty()) {
            vars.insert("VIBE_UI_LANG".into(), lang.into());
        }
        if let Some(tier) = ui_tier.map(str::trim).filter(|s| !s.is_empty()) {
            if !matches!(tier, "T3" | "t3" | "3") {
                vars.remove("COLORTERM");
            }
            vars.insert("VIBE_UI_TIER".into(), tier.into());
        }
        vars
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
    let ru_t0 = p.variables_from(0, Some("ru"), Some("T0"));
    assert_eq!(ru_t0["VIBE_UI_LANG"], "ru");
    assert_eq!(ru_t0["VIBE_UI_TIER"], "T0");
    assert!(!ru_t0.contains_key("COLORTERM"));
    let en_t3 = p.variables_from(1, Some("en"), Some("T3"));
    assert_eq!(en_t3["VIBE_UI_LANG"], "en");
    assert_eq!(en_t3["VIBE_UI_TIER"], "T3");
    assert_eq!(en_t3["COLORTERM"], "truecolor");
}

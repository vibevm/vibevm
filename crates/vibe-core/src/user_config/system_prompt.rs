//! User-owned prefix preferences and the Antigravity carrier vocabulary.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-USER-USE-PREFIX");

use super::{UserConfig, UserConfigError};
use serde::{Deserialize, Serialize};
use specmark::spec;
use std::{path::PathBuf, str::FromStr};

/// How Antigravity receives a launch prefix.
/// ```
/// use vibe_core::user_config::AgyCarrierMode;
/// assert_eq!(AgyCarrierMode::default().as_str(), "hook");
/// assert_eq!("agent".parse(), Ok(AgyCarrierMode::Agent));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY")]
pub enum AgyCarrierMode {
    /// Inject through the session-start hook.
    #[default]
    Hook,
    /// Launch with a custom main agent.
    Agent,
}

impl AgyCarrierMode {
    /// The spelling used on the command line and in TOML.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Hook => "hook",
            Self::Agent => "agent",
        }
    }
}

impl FromStr for AgyCarrierMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "hook" => Ok(Self::Hook),
            "agent" => Ok(Self::Agent),
            _ => Err(format!(
                "unknown agy carrier `{s}`; expected `hook` or `agent`"
            )),
        }
    }
}

/// A user's prefix preference for one harness.
/// ```
/// use vibe_core::user_config::UserHarnessPrefixConfig;
/// assert_eq!(UserHarnessPrefixConfig::default().use_prefix, None);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UserHarnessPrefixConfig {
    /// Overrides the global preference when present.
    pub use_prefix: Option<bool>,
}

/// Antigravity accepts a carrier preference alongside its prefix switch.
/// ```
/// use vibe_core::user_config::AgyUserHarnessConfig;
/// assert_eq!(AgyUserHarnessConfig::default().carrier, None);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgyUserHarnessConfig {
    /// Overrides the global preference when present.
    pub use_prefix: Option<bool>,
    /// Overrides the project's carrier when present.
    pub carrier: Option<AgyCarrierMode>,
}

/// The supported `[system_prompt.harness.<name>]` user sections.
/// ```
/// use vibe_core::user_config::UserHarnessPrefixTable;
/// assert_eq!(UserHarnessPrefixTable::default().agy, None);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UserHarnessPrefixTable {
    pub claude: Option<UserHarnessPrefixConfig>,
    pub codex: Option<UserHarnessPrefixConfig>,
    pub opencode: Option<UserHarnessPrefixConfig>,
    pub qwen: Option<UserHarnessPrefixConfig>,
    pub hermes: Option<UserHarnessPrefixConfig>,
    pub pi: Option<UserHarnessPrefixConfig>,
    pub agy: Option<AgyUserHarnessConfig>,
}

impl UserHarnessPrefixTable {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `[system_prompt]` in the user's own configuration file.
/// ```
/// use vibe_core::user_config::SystemPromptUserConfig;
/// assert!(SystemPromptUserConfig::default().effective_use_prefix("agy"));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SystemPromptUserConfig {
    /// Default for harnesses without a preference of their own.
    pub use_prefix: Option<bool>,
    /// Per-harness overrides.
    #[serde(default, skip_serializing_if = "UserHarnessPrefixTable::is_empty")]
    pub harness: UserHarnessPrefixTable,
}

impl SystemPromptUserConfig {
    /// Resolve a harness override, then the global switch, then built-in `true`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-USER-USE-PREFIX")]
    pub fn effective_use_prefix(&self, harness: &str) -> bool {
        self.harness_use_prefix(harness)
            .or(self.use_prefix)
            .unwrap_or(true)
    }

    /// The user's explicit per-harness switch, before applying defaults.
    pub fn harness_use_prefix(&self, harness: &str) -> Option<bool> {
        match harness {
            "claude" => self.harness.claude.as_ref(),
            "codex" => self.harness.codex.as_ref(),
            "opencode" => self.harness.opencode.as_ref(),
            "qwen" => self.harness.qwen.as_ref(),
            "hermes" => self.harness.hermes.as_ref(),
            "pi" => self.harness.pi.as_ref(),
            "agy" => return self.harness.agy.as_ref()?.use_prefix,
            _ => None,
        }?
        .use_prefix
    }

    /// The user's carrier preference, before applying project or built-in defaults.
    pub fn agy_carrier(&self) -> Option<AgyCarrierMode> {
        self.harness.agy.as_ref()?.carrier
    }

    /// Whether this whole section can be omitted from the user's file.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl UserConfig {
    /// Save to the same path as [`Self::load_own`], returning the path written.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-USER-USE-PREFIX")]
    pub fn save_own(&self) -> Result<PathBuf, UserConfigError> {
        let path = Self::default_path().ok_or(UserConfigError::NoDefaultPath)?;
        self.save_to(&path)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agy_default_config_leaves_serialized_bytes_unchanged() {
        assert_eq!(toml::to_string(&UserConfig::default()).unwrap(), "");
    }

    #[test]
    fn agy_prefix_precedence_and_round_trip() {
        let harnesses = ["claude", "codex", "opencode", "qwen", "hermes", "pi", "agy"];
        for name in harnesses {
            let default = SystemPromptUserConfig::default();
            assert_eq!(default.harness_use_prefix(name), None);
            assert!(default.effective_use_prefix(name));
            for global in [true, false] {
                let mut text = format!("[system_prompt]\nuse_prefix = {global}\n");
                let cfg: UserConfig = toml::from_str(&text).unwrap();
                assert_eq!(cfg.system_prompt.effective_use_prefix(name), global);
                text += &format!("[system_prompt.harness.{name}]\nuse_prefix = {}\n", !global);
                if name == "agy" {
                    text += "carrier = 'agent'\n";
                }
                let cfg: UserConfig = toml::from_str(&text).unwrap();
                for other in harnesses {
                    assert_eq!(
                        cfg.system_prompt.harness_use_prefix(other),
                        (name == other).then_some(!global)
                    );
                    assert_eq!(
                        cfg.system_prompt.effective_use_prefix(other),
                        if name == other { !global } else { global }
                    );
                }
                assert_eq!(
                    cfg.system_prompt.agy_carrier(),
                    (name == "agy").then_some(AgyCarrierMode::Agent)
                );
                assert_eq!(
                    toml::from_str::<UserConfig>(&toml::to_string(&cfg).unwrap()).unwrap(),
                    cfg
                );
            }
        }
    }

    #[test]
    fn agy_user_config_rejects_unknown_names_fields_and_carriers() {
        for bad in [
            "[system_prompt]\nuse_prefx=false",
            "[system_prompt.harness.gemini]",
            "[system_prompt.harness.codex]\ncarrier='agent'",
            "[system_prompt.harness.agy]\ncarier='hook'",
            "[system_prompt.harness.agy]\ncarrier='typo'",
        ] {
            assert!(toml::from_str::<UserConfig>(bad).is_err(), "{bad}");
        }
        for mode in [AgyCarrierMode::Hook, AgyCarrierMode::Agent] {
            assert_eq!(mode.as_str().parse(), Ok(mode));
        }
        assert!("typo".parse::<AgyCarrierMode>().is_err());
    }

    #[test]
    fn agy_save_own_uses_selected_config_path() {
        const CHILD: &str = "VIBE_TEST_AGY_SAVE_OWN_ROOT";
        if let Some(root) = std::env::var_os(CHILD) {
            let root = PathBuf::from(root);
            let expected = if std::env::var_os("VIBEVM_USER_CONFIG").is_some() {
                root.join("override.toml")
            } else {
                root.join("settings/config.toml")
            };
            let cfg: UserConfig = toml::from_str("[system_prompt]\nuse_prefix=false").unwrap();
            assert_eq!(cfg.save_own().unwrap(), expected);
            assert_eq!(UserConfig::load_from(&expected).unwrap(), cfg);
            return;
        }
        for explicit in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child
                .args([
                    "--exact",
                    "user_config::system_prompt::tests::agy_save_own_uses_selected_config_path",
                ])
                .env(CHILD, dir.path())
                .env("VIBE_SETTINGS", dir.path().join("settings"))
                .env_remove("VIBEVM_USER_CONFIG");
            if explicit {
                child.env("VIBEVM_USER_CONFIG", dir.path().join("override.toml"));
            }
            assert!(child.status().unwrap().success());
            assert_eq!(dir.path().join("override.toml").is_file(), explicit);
            assert_eq!(dir.path().join("settings/config.toml").is_file(), !explicit);
        }
    }
}

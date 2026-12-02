//! `[init]` — the defaults `vibe init` remembers between runs.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-011#materialise-diff");

use std::{fs, io::ErrorKind, path::Path};

use anyhow::Context;
use serde::{Deserialize, Deserializer, Serialize};
use specmark::spec;

use crate::Group;

/// `[init]` section — defaults persisted from `vibe init` prompts.
///
/// ```
/// use vibe_core::user_config::InitConfig;
///
/// let c = InitConfig::default();
/// assert!(c.last_author.is_none());
/// assert!(c.is_default());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InitConfig {
    /// The author name entered in the last interactive `vibe init`.
    /// Saved on first use, updated when the user enters a different
    /// value. Reused as the default for subsequent inits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_author: Option<String>,

    /// Reverse-DNS group to use when initializing a project without an explicit group.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_default_group"
    )]
    pub default_group: Option<String>,
}

fn read_default_group<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|value| {
            Group::parse(&value)
                .ok()
                .filter(|group| group.as_str().contains('.'))
                .map(String::from)
                .ok_or_else(|| {
                    serde::de::Error::custom("init.default_group must be a reverse-DNS group")
                })
        })
        .transpose()
}

impl InitConfig {
    /// Read the `[init]` preferences at the supplied `settings.toml` path.
    /// A missing file or table uses defaults without creating or updating the file.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-086#INIT-SETTINGS-DEFAULT-GROUP"
    )]
    pub fn from_settings_file(path: &Path) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        struct Settings {
            #[serde(default)]
            init: InitConfig,
        }

        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err).with_context(|| format!("reading {}", path.display())),
        };
        let settings: Settings =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        Ok(settings.init)
    }

    pub fn is_default(&self) -> bool {
        *self == InitConfig::default()
    }
}

#[cfg(test)]
mod tests {
    specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-SETTINGS-DEFAULT-GROUP");

    use super::*;
    use crate::user_config::UserConfig;
    use specmark::verifies;

    #[test]
    #[verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-SETTINGS-DEFAULT-GROUP")]
    fn foundation_init_settings() -> anyhow::Result<()> {
        for text in ["", "[init]", "[init]\nlast_author = 'A'"] {
            let config: UserConfig = toml::from_str(text)?;
            assert_eq!(config.init.default_group, None);
            assert!(!toml::to_string(&config)?.contains("default_group"));
        }

        let config: UserConfig = toml::from_str("[init]\ndefault_group = \"org.fixture\"")?;
        assert_eq!(config.init.default_group.as_deref(), Some("org.fixture"));
        for invalid in ["single", "org.-bad", "org.bad_name"] {
            let text = format!("[init]\ndefault_group = '{invalid}'");
            let err = toml::from_str::<UserConfig>(&text).unwrap_err();
            assert!(
                err.to_string()
                    .contains("init.default_group must be a reverse-DNS group")
            );
        }
        assert!(toml::from_str::<UserConfig>("[init]\ndefault_groups = 'org.fixture'").is_err());
        Ok(())
    }

    #[test]
    #[verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-SETTINGS-DEFAULT-GROUP")]
    fn foundation_init_settings_file() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.toml");
        assert_eq!(
            InitConfig::from_settings_file(&path)?,
            InitConfig::default()
        );
        assert!(!path.exists());

        let text = "[other]\nkey = true\n[init]\ndefault_group = ' org.fixture '";
        fs::write(&path, text)?;
        assert_eq!(
            InitConfig::from_settings_file(&path)?
                .default_group
                .as_deref(),
            Some("org.fixture")
        );
        assert_eq!(fs::read_to_string(&path)?, text);

        fs::write(&path, "[init]\ndefault_groups = 'org.fixture'")?;
        assert!(InitConfig::from_settings_file(&path).is_err());
        Ok(())
    }
}

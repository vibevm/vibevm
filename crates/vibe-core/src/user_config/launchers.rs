//! `[launchers]` — user and site defaults for launcher generation mode and
//! system-launcher registration.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launch-points");

use serde::{Deserialize, Serialize};
use specmark::spec;

/// How vibe creates launchers for installed applications.
///
/// ```
/// use vibe_core::user_config::LauncherModeConfig;
///
/// let mode: LauncherModeConfig = serde_json::from_str("\"script\"").unwrap();
/// assert_eq!(mode, LauncherModeConfig::Script);
/// assert_eq!(LauncherModeConfig::default(), LauncherModeConfig::Binary);
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launch-points")]
pub enum LauncherModeConfig {
    /// Native compiled wrapper executable (default).
    #[default]
    Binary,
    /// Legacy shell / batch script shim.
    Script,
}

/// `[launchers]` section — launcher generation mode and system-launcher
/// defaults.
///
/// Both fields are `Option` so an absent key in the user's `config.toml`
/// falls back to the applied site profile in
/// [`crate::user_config::UserConfig::over_site`].
///
/// ```
/// use vibe_core::user_config::{LauncherModeConfig, LaunchersConfig};
///
/// let defaults = LaunchersConfig::default();
/// assert!(defaults.is_default());
/// assert_eq!(defaults.effective_mode(), LauncherModeConfig::Binary);
/// assert!(!defaults.effective_system(None, None, None));
///
/// let cfg: LaunchersConfig = toml::from_str("mode = \"script\"\nsystem = true\n").unwrap();
/// assert!(!cfg.is_default());
/// assert_eq!(cfg.effective_mode(), LauncherModeConfig::Script);
/// assert!(cfg.effective_system(None, Some(false), Some(false)));
/// assert!(!cfg.effective_system(Some(false), Some(true), Some(true)));
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launch-points")]
pub struct LaunchersConfig {
    /// `mode = "binary" | "script"`; absent means [`LauncherModeConfig::Binary`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<LauncherModeConfig>,
    /// `system = true | false`; absent defers to launcher and application
    /// manifest declarations, then `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<bool>,
}

impl LaunchersConfig {
    /// `true` for the all-empty section — lets the serializer skip
    /// `[launchers]` entirely when unset.
    ///
    /// ```
    /// use vibe_core::user_config::{LauncherModeConfig, LaunchersConfig};
    ///
    /// assert!(LaunchersConfig::default().is_default());
    /// let set = LaunchersConfig {
    ///     mode: Some(LauncherModeConfig::Script),
    ///     system: None,
    /// };
    /// assert!(!set.is_default());
    /// ```
    pub fn is_default(&self) -> bool {
        *self == LaunchersConfig::default()
    }

    /// The declared launcher mode, else [`LauncherModeConfig::Binary`].
    ///
    /// ```
    /// use vibe_core::user_config::{LauncherModeConfig, LaunchersConfig};
    ///
    /// assert_eq!(LaunchersConfig::default().effective_mode(), LauncherModeConfig::Binary);
    /// let script = LaunchersConfig {
    ///     mode: Some(LauncherModeConfig::Script),
    ///     system: None,
    /// };
    /// assert_eq!(script.effective_mode(), LauncherModeConfig::Script);
    /// ```
    pub fn effective_mode(&self) -> LauncherModeConfig {
        self.mode.unwrap_or_default()
    }

    /// Resolve whether a launcher should be registered as a system launcher
    /// using the precedence ladder `CLI > user/site config > launcher decl >
    /// app decl > false`.
    ///
    /// ```
    /// use vibe_core::user_config::LaunchersConfig;
    ///
    /// let cfg = LaunchersConfig {
    ///     mode: None,
    ///     system: Some(true),
    /// };
    /// assert!(!cfg.effective_system(Some(false), Some(true), Some(true)));
    /// assert!(cfg.effective_system(None, Some(false), Some(false)));
    /// assert!(LaunchersConfig::default().effective_system(None, Some(true), Some(false)));
    /// assert!(LaunchersConfig::default().effective_system(None, None, Some(true)));
    /// assert!(!LaunchersConfig::default().effective_system(None, None, None));
    /// ```
    pub fn effective_system(
        &self,
        cli_override: Option<bool>,
        launcher_decl: Option<bool>,
        app_decl: Option<bool>,
    ) -> bool {
        cli_override
            .or(self.system)
            .or(launcher_decl)
            .or(app_decl)
            .unwrap_or(false)
    }

    /// Layer this (user) `[launchers]` table over a site profile's
    /// `[launchers]`. Each key falls back to `site` only when absent in `self`.
    ///
    /// ```
    /// use vibe_core::user_config::{LauncherModeConfig, LaunchersConfig};
    ///
    /// let site = LaunchersConfig {
    ///     mode: Some(LauncherModeConfig::Script),
    ///     system: Some(true),
    /// };
    /// let user = LaunchersConfig {
    ///     mode: Some(LauncherModeConfig::Binary),
    ///     system: None,
    /// };
    /// let merged = user.over(&site);
    /// assert_eq!(merged.mode, Some(LauncherModeConfig::Binary));
    /// assert_eq!(merged.system, Some(true));
    /// ```
    pub fn over(self, site: &Self) -> Self {
        Self {
            mode: self.mode.or(site.mode),
            system: self.system.or(site.system),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LauncherModeConfig, LaunchersConfig};
    use crate::site_profile::SiteProfile;
    use crate::user_config::UserConfig;

    #[test]
    fn launchers_config_over_site_and_precedence_ladder_work()
    -> Result<(), Box<dyn std::error::Error>> {
        // Default config omits `[launchers]` when serialized.
        let empty = UserConfig::default();
        assert!(empty.launchers.is_default());
        assert_eq!(empty.launchers.effective_mode(), LauncherModeConfig::Binary);
        assert!(!empty.launchers.effective_system(None, None, None));
        let rendered = toml::to_string(&empty)?;
        assert!(
            !rendered.contains("launchers"),
            "default launchers must be skipped on serialize: {rendered}"
        );

        // Site profile `[launchers]` parses, projects through `user_config_layer()`,
        // and layers beneath user `config.toml` in `over_site()`.
        let site = SiteProfile::parse(
            "schema = 1\n[launchers]\nmode = 'script'\nsystem = true\n",
            "corp.toml",
        )?;
        assert_eq!(site.launchers.mode, Some(LauncherModeConfig::Script));
        assert_eq!(site.launchers.system, Some(true));
        assert_eq!(site.user_config_layer().launchers, site.launchers);

        let from_site = UserConfig::default().over_site(&site);
        assert_eq!(
            from_site.launchers.effective_mode(),
            LauncherModeConfig::Script
        );
        assert_eq!(from_site.launchers.system, Some(true));

        // User overrides `mode` while inheriting `system` from site.
        let user_mode_only: UserConfig = toml::from_str("[launchers]\nmode = \"binary\"\n")?;
        let merged = user_mode_only.over_site(&site);
        assert_eq!(
            merged.launchers.effective_mode(),
            LauncherModeConfig::Binary
        );
        assert_eq!(merged.launchers.system, Some(true));

        // User explicitly sets `system = false`, overriding site `system = true`.
        let user_system_false: UserConfig = toml::from_str("[launchers]\nsystem = false\n")?;
        let merged = user_system_false.over_site(&site);
        assert_eq!(
            merged.launchers.effective_mode(),
            LauncherModeConfig::Script
        );
        assert_eq!(merged.launchers.system, Some(false));
        assert!(
            !merged
                .launchers
                .effective_system(None, Some(true), Some(true))
        );

        // Full precedence ladder: CLI > user/site config > launcher > app > false.
        let unset = LaunchersConfig::default();
        assert!(!unset.effective_system(None, None, None));
        assert!(unset.effective_system(None, None, Some(true)));
        assert!(!unset.effective_system(None, Some(false), Some(true)));
        assert!(unset.effective_system(None, Some(true), Some(false)));

        let config_true = LaunchersConfig {
            mode: None,
            system: Some(true),
        };
        assert!(config_true.effective_system(None, Some(false), Some(false)));
        assert!(!config_true.effective_system(Some(false), Some(true), Some(true)));

        let config_false = LaunchersConfig {
            mode: None,
            system: Some(false),
        };
        assert!(!config_false.effective_system(None, Some(true), Some(true)));
        assert!(config_false.effective_system(Some(true), Some(false), Some(false)));

        // Unknown fields in `[launchers]` are rejected.
        assert!(toml::from_str::<LaunchersConfig>("bogus = true\n").is_err());
        assert!(
            SiteProfile::parse("schema = 1\n[launchers]\nbogus = true\n", "corp.toml").is_err()
        );

        Ok(())
    }
}

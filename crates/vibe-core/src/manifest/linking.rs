//! Manifest `[linking]` and `[install]` policy sections for `vibe.toml`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries");

use serde::{Deserialize, Serialize};
use specmark::spec;

pub use crate::user_config::{
    LinkingConfig, LinkingModeChoice, ParseLinkingModeError, resolve_linking_mode,
};

/// `[install]` — project-level installation policy settings in `vibe.toml`.
///
/// ```
/// use vibe_core::manifest::InstallPolicyConfig;
///
/// let cfg: InstallPolicyConfig = toml::from_str("gitignore_deps = true").unwrap();
/// assert_eq!(cfg.gitignore_deps, Some(true));
/// assert!(!cfg.is_empty());
/// assert!(InstallPolicyConfig::default().is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub struct InstallPolicyConfig {
    /// Whether `vibe install` automatically ensures `vibedeps/` is ignored in
    /// `.gitignore`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gitignore_deps: Option<bool>,
}

impl InstallPolicyConfig {
    /// `true` when no policy key is set — lets serializers omit `[install]`
    /// for `1.0.15` compatibility.
    ///
    /// ```
    /// use vibe_core::manifest::InstallPolicyConfig;
    ///
    /// assert!(InstallPolicyConfig::default().is_empty());
    /// let set = InstallPolicyConfig {
    ///     gitignore_deps: Some(false),
    /// };
    /// assert!(!set.is_empty());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn is_empty(&self) -> bool {
        self.gitignore_deps.is_none()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::manifest::{InstallPolicyConfig, LinkingModeChoice, Manifest};

    #[test]
    fn manifest_round_trips_linking_and_install_sections() {
        let raw = r#"
[project]
name = "demo"
version = "1.0.0"

[linking]
mode = "hardlink"
vibedeps_target = "/srv/shared-deps"

[install]
gitignore_deps = true
"#;
        let m = Manifest::parse_str(raw).unwrap();
        assert_eq!(m.linking.mode, Some(LinkingModeChoice::Hardlink));
        assert_eq!(
            m.linking.vibedeps_target,
            Some(PathBuf::from("/srv/shared-deps"))
        );
        assert_eq!(
            m.install,
            InstallPolicyConfig {
                gitignore_deps: Some(true),
            }
        );
        let rendered = toml::to_string_pretty(&m).unwrap();
        assert!(rendered.contains("[linking]"), "{rendered}");
        assert!(rendered.contains("mode = \"hardlink\""), "{rendered}");
        assert!(rendered.contains("[install]"), "{rendered}");
        assert!(rendered.contains("gitignore_deps = true"), "{rendered}");
        let back = Manifest::parse_str(&rendered).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn manifest_1_0_15_compat_omits_empty_linking_and_install() {
        let raw = r#"
[project]
name = "legacy"
version = "1.0.15"
"#;
        let m = Manifest::parse_str(raw).unwrap();
        assert!(m.linking.is_empty());
        assert!(m.install.is_empty());
        let rendered = toml::to_string_pretty(&m).unwrap();
        assert!(!rendered.contains("[linking]"), "{rendered}");
        assert!(!rendered.contains("[install]"), "{rendered}");
        let back = Manifest::parse_str(&rendered).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn manifest_rejects_unknown_fields_in_linking_and_install() {
        let bad_linking = "[project]\nname = \"a\"\nversion = \"1.0.0\"\n[linking]\nbogus = 1\n";
        assert!(Manifest::parse_str(bad_linking).is_err());

        let bad_install = "[project]\nname = \"a\"\nversion = \"1.0.0\"\n[install]\nbogus = true\n";
        assert!(Manifest::parse_str(bad_install).is_err());
    }
}

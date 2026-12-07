//! 3-tier dependency linking configuration (`[linking]`) and mode resolution
//! shared across user `config.toml`, `site-profile.toml`, and project
//! `vibe.toml`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries");

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use specmark::spec;

/// Dependency materialisation linking mode (`[linking].mode` and CLI
/// `--link-mode`).
///
/// ```
/// use std::str::FromStr;
/// use vibe_core::user_config::LinkingModeChoice;
///
/// assert_eq!(LinkingModeChoice::default(), LinkingModeChoice::Auto);
/// assert_eq!(
///     LinkingModeChoice::from_str("reflink").unwrap(),
///     LinkingModeChoice::Reflink
/// );
/// assert_eq!(LinkingModeChoice::Hardlink.to_string(), "hardlink");
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub enum LinkingModeChoice {
    /// Pick the best available mode for the filesystem (reflink, then copy).
    #[default]
    Auto,
    /// Copy-on-write clone (`reflink`).
    Reflink,
    /// Hard-linked files sharing inodes.
    Hardlink,
    /// Independent byte-for-byte copy.
    Copy,
    /// Symbolic links into the store.
    Symlink,
}

impl LinkingModeChoice {
    /// Canonical kebab-case wire spelling of this mode.
    ///
    /// ```
    /// use vibe_core::user_config::LinkingModeChoice;
    ///
    /// assert_eq!(LinkingModeChoice::Auto.as_str(), "auto");
    /// assert_eq!(LinkingModeChoice::Symlink.as_str(), "symlink");
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Reflink => "reflink",
            Self::Hardlink => "hardlink",
            Self::Copy => "copy",
            Self::Symlink => "symlink",
        }
    }
}

impl fmt::Display for LinkingModeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unknown [`LinkingModeChoice`] string.
///
/// ```
/// use std::str::FromStr;
/// use vibe_core::user_config::{LinkingModeChoice, ParseLinkingModeError};
///
/// let err: ParseLinkingModeError = LinkingModeChoice::from_str("bogus").unwrap_err();
/// assert_eq!(err.input, "bogus");
/// assert!(err.to_string().contains("bogus"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown linking mode `{input}` (expected one of: auto, reflink, hardlink, copy, symlink)")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub struct ParseLinkingModeError {
    pub input: String,
}

impl FromStr for LinkingModeChoice {
    type Err = ParseLinkingModeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "auto" => Ok(Self::Auto),
            "reflink" => Ok(Self::Reflink),
            "hardlink" => Ok(Self::Hardlink),
            "copy" => Ok(Self::Copy),
            "symlink" => Ok(Self::Symlink),
            _ => Err(ParseLinkingModeError {
                input: s.to_owned(),
            }),
        }
    }
}

/// `[linking]` section — dependency materialisation linking preferences.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_core::user_config::{LinkingConfig, LinkingModeChoice};
///
/// let cfg: LinkingConfig = toml::from_str(
///     "mode = \"reflink\"\nvibedeps_target = \"/srv/vibe-store\"\n",
/// )
/// .unwrap();
/// assert_eq!(cfg.mode, Some(LinkingModeChoice::Reflink));
/// assert_eq!(cfg.vibedeps_target, Some(PathBuf::from("/srv/vibe-store")));
/// assert!(!cfg.is_empty());
/// assert!(LinkingConfig::default().is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub struct LinkingConfig {
    /// Preferred linking mode; `None` defers to the next precedence tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<LinkingModeChoice>,
    /// Optional target directory or store override for `vibedeps/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vibedeps_target: Option<PathBuf>,
}

impl LinkingConfig {
    /// `true` when no field is set — lets serializers omit `[linking]` for
    /// `1.0.15` backwards compatibility.
    ///
    /// ```
    /// use vibe_core::user_config::{LinkingConfig, LinkingModeChoice};
    ///
    /// assert!(LinkingConfig::default().is_empty());
    /// let set = LinkingConfig {
    ///     mode: Some(LinkingModeChoice::Copy),
    ///     vibedeps_target: None,
    /// };
    /// assert!(!set.is_empty());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn is_empty(&self) -> bool {
        self.mode.is_none() && self.vibedeps_target.is_none()
    }

    /// Layer `self` over a lower-precedence [`LinkingConfig`], keeping each
    /// field from `self` when present and falling back to `lower` otherwise.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_core::user_config::{LinkingConfig, LinkingModeChoice};
    ///
    /// let site = LinkingConfig {
    ///     mode: Some(LinkingModeChoice::Copy),
    ///     vibedeps_target: Some(PathBuf::from("/srv/site")),
    /// };
    /// let user = LinkingConfig {
    ///     mode: Some(LinkingModeChoice::Reflink),
    ///     vibedeps_target: None,
    /// };
    /// let merged = user.over(&site);
    /// assert_eq!(merged.mode, Some(LinkingModeChoice::Reflink));
    /// assert_eq!(merged.vibedeps_target, Some(PathBuf::from("/srv/site")));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn over(self, lower: &Self) -> Self {
        Self {
            mode: self.mode.or(lower.mode),
            vibedeps_target: self
                .vibedeps_target
                .or_else(|| lower.vibedeps_target.clone()),
        }
    }
}

/// Resolve the effective [`LinkingModeChoice`] using exact precedence:
/// `CLI > worktree_local > project > user_global`, defaulting to
/// [`LinkingModeChoice::Auto`].
///
/// ```
/// use vibe_core::user_config::{LinkingModeChoice, resolve_linking_mode};
///
/// assert_eq!(
///     resolve_linking_mode(None, None, None, None),
///     LinkingModeChoice::Auto
/// );
/// assert_eq!(
///     resolve_linking_mode(
///         None,
///         Some(LinkingModeChoice::Hardlink),
///         Some(LinkingModeChoice::Reflink),
///         Some(LinkingModeChoice::Copy),
///     ),
///     LinkingModeChoice::Hardlink
/// );
/// assert_eq!(
///     resolve_linking_mode(
///         Some(LinkingModeChoice::Symlink),
///         Some(LinkingModeChoice::Hardlink),
///         Some(LinkingModeChoice::Reflink),
///         Some(LinkingModeChoice::Copy),
///     ),
///     LinkingModeChoice::Symlink
/// );
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub fn resolve_linking_mode(
    cli: Option<LinkingModeChoice>,
    worktree_local: Option<LinkingModeChoice>,
    project: Option<LinkingModeChoice>,
    user_global: Option<LinkingModeChoice>,
) -> LinkingModeChoice {
    cli.or(worktree_local)
        .or(project)
        .or(user_global)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site_profile::SiteProfile;
    use crate::user_config::{InstallConfig, UserConfig};

    #[test]
    fn linking_mode_choice_round_trips_str_and_serde() {
        for (variant, expected) in [
            (LinkingModeChoice::Auto, "auto"),
            (LinkingModeChoice::Reflink, "reflink"),
            (LinkingModeChoice::Hardlink, "hardlink"),
            (LinkingModeChoice::Copy, "copy"),
            (LinkingModeChoice::Symlink, "symlink"),
        ] {
            assert_eq!(variant.as_str(), expected);
            assert_eq!(variant.to_string(), expected);
            assert_eq!(LinkingModeChoice::from_str(expected).unwrap(), variant);
            let cfg = LinkingConfig {
                mode: Some(variant),
                vibedeps_target: None,
            };
            let rendered = toml::to_string(&cfg).unwrap();
            assert!(rendered.contains(&format!("mode = \"{expected}\"")));
            let back: LinkingConfig = toml::from_str(&rendered).unwrap();
            assert_eq!(back, cfg);
        }
        assert!(LinkingModeChoice::from_str("unknown").is_err());
    }

    #[test]
    fn resolve_linking_mode_enforces_exact_precedence() {
        assert_eq!(
            resolve_linking_mode(None, None, None, None),
            LinkingModeChoice::Auto
        );
        assert_eq!(
            resolve_linking_mode(None, None, None, Some(LinkingModeChoice::Copy)),
            LinkingModeChoice::Copy
        );
        assert_eq!(
            resolve_linking_mode(
                None,
                None,
                Some(LinkingModeChoice::Reflink),
                Some(LinkingModeChoice::Copy),
            ),
            LinkingModeChoice::Reflink
        );
        assert_eq!(
            resolve_linking_mode(
                None,
                Some(LinkingModeChoice::Hardlink),
                Some(LinkingModeChoice::Reflink),
                Some(LinkingModeChoice::Copy),
            ),
            LinkingModeChoice::Hardlink
        );
        assert_eq!(
            resolve_linking_mode(
                Some(LinkingModeChoice::Symlink),
                Some(LinkingModeChoice::Hardlink),
                Some(LinkingModeChoice::Reflink),
                Some(LinkingModeChoice::Copy),
            ),
            LinkingModeChoice::Symlink
        );
    }

    #[test]
    fn user_config_round_trips_linking_and_install_gitignore_deps() {
        let raw = r#"
[install]
slot_integrity = "verify"
gitignore_deps = true

[linking]
mode = "reflink"
vibedeps_target = "/srv/vibe-store"
"#;
        let cfg: UserConfig = toml::from_str(raw).unwrap();
        assert_eq!(cfg.install.gitignore_deps, Some(true));
        assert_eq!(cfg.linking.mode, Some(LinkingModeChoice::Reflink));
        assert_eq!(
            cfg.linking.vibedeps_target,
            Some(PathBuf::from("/srv/vibe-store"))
        );
        let rendered = toml::to_string_pretty(&cfg).unwrap();
        assert!(rendered.contains("[linking]"), "{rendered}");
        assert!(rendered.contains("gitignore_deps = true"), "{rendered}");
        let back: UserConfig = toml::from_str(&rendered).unwrap();
        assert_eq!(back, cfg);
    }

    #[test]
    fn user_config_1_0_15_compat_omits_empty_linking_and_gitignore_deps() {
        let raw = "[install]\nslot_integrity = \"verify\"\n";
        let cfg: UserConfig = toml::from_str(raw).unwrap();
        assert!(cfg.linking.is_empty());
        assert_eq!(cfg.install.gitignore_deps, None);
        assert!(!cfg.install.is_default());
        let rendered = toml::to_string_pretty(&cfg).unwrap();
        assert!(!rendered.contains("[linking]"), "{rendered}");
        assert!(!rendered.contains("gitignore_deps"), "{rendered}");
        assert!(InstallConfig::default().is_default());
    }

    #[test]
    fn user_config_rejects_unknown_linking_field() {
        let bad = "[linking]\nmode = \"auto\"\nunknown = 1\n";
        assert!(toml::from_str::<UserConfig>(bad).is_err());
    }

    #[test]
    fn site_profile_linking_layers_under_user_config_and_omits_when_empty() {
        let plain = SiteProfile::parse("schema = 1\nname = 'corp'\n", "corp.toml").unwrap();
        assert!(plain.linking.is_empty());
        let rendered_plain = toml::to_string(&plain).unwrap();
        assert!(!rendered_plain.contains("[linking]"), "{rendered_plain}");

        let with_linking = SiteProfile::parse(
            "schema = 1\n[linking]\nmode = 'copy'\nvibedeps_target = '/srv/site-deps'\n",
            "corp.toml",
        )
        .unwrap();
        assert_eq!(with_linking.linking.mode, Some(LinkingModeChoice::Copy));
        assert_eq!(
            with_linking.user_config_layer().linking.mode,
            Some(LinkingModeChoice::Copy)
        );

        let user: UserConfig = toml::from_str("[linking]\nmode = 'reflink'\n").unwrap();
        let effective = user.over_site(&with_linking);
        assert_eq!(effective.linking.mode, Some(LinkingModeChoice::Reflink));
        assert_eq!(
            effective.linking.vibedeps_target,
            Some(PathBuf::from("/srv/site-deps"))
        );
    }
}

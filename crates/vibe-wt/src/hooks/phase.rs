#![deny(unsafe_code)]
use crate::config::HooksConfig;
use serde::{Deserialize, Serialize};
use std::fmt;
/// Lifecycle phases supported by `vwt` hooks.
///
/// ```
/// use vibe_wt::hooks::HookPhase;
///
/// assert_eq!(HookPhase::PreSwitch.as_str(), "pre-switch");
/// assert_eq!(HookPhase::PostRemove.to_string(), "post-remove");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum HookPhase {
    /// Executed before switching worktrees.
    PreSwitch,
    /// Executed after switching worktrees.
    PostSwitch,
    /// Executed before hydrating/initializing a worktree.
    PreInit,
    /// Executed after hydrating/initializing a worktree.
    PostInit,
    /// Executed before merging a worktree branch into its target.
    PreMerge,
    /// Executed after merging a worktree branch into its target.
    PostMerge,
    /// Executed before removing a worktree.
    PreRemove,
    /// Executed after removing a worktree.
    PostRemove,
}

impl HookPhase {
    /// Canonical kebab-case phase name.
    ///
    /// ```
    /// use vibe_wt::hooks::HookPhase;
    ///
    /// assert_eq!(HookPhase::PostInit.as_str(), "post-init");
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PreSwitch => "pre-switch",
            Self::PostSwitch => "post-switch",
            Self::PreInit => "pre-init",
            Self::PostInit => "post-init",
            Self::PreMerge => "pre-merge",
            Self::PostMerge => "post-merge",
            Self::PreRemove => "pre-remove",
            Self::PostRemove => "post-remove",
        }
    }

    /// Return all hook phases in lifecycle order.
    ///
    /// ```
    /// use vibe_wt::hooks::HookPhase;
    ///
    /// assert_eq!(HookPhase::all().len(), 8);
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn all() -> [Self; 8] {
        [
            Self::PreSwitch,
            Self::PostSwitch,
            Self::PreInit,
            Self::PostInit,
            Self::PreMerge,
            Self::PostMerge,
            Self::PreRemove,
            Self::PostRemove,
        ]
    }

    pub(crate) fn commands_in(self, hooks: &HooksConfig) -> &[String] {
        match self {
            Self::PreSwitch => &hooks.pre_switch,
            Self::PostSwitch => &hooks.post_switch,
            Self::PreInit => &hooks.pre_init,
            Self::PostInit => &hooks.post_init,
            Self::PreMerge => &hooks.pre_merge,
            Self::PostMerge => &hooks.post_merge,
            Self::PreRemove => &hooks.pre_remove,
            Self::PostRemove => &hooks.post_remove,
        }
    }
}

impl fmt::Display for HookPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

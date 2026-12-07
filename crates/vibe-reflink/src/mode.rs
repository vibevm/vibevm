//! Linking strategies, options, and operation statistics.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::LinkError;

/// Strategy used to materialize a file or directory tree at a destination.
///
/// ```
/// use std::str::FromStr;
/// use vibe_reflink::LinkMode;
///
/// assert_eq!(LinkMode::default(), LinkMode::Auto);
/// assert_eq!(LinkMode::from_str("reflink").unwrap(), LinkMode::Reflink);
/// assert_eq!(LinkMode::Hardlink.to_string(), "hardlink");
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub enum LinkMode {
    /// Try CoW reflink first and fall back to a regular byte copy if unsupported.
    #[default]
    Auto,
    /// Require CoW reflink; fail with [`LinkError::ReflinkUnsupported`] otherwise.
    Reflink,
    /// Create a filesystem hardlink (requires same volume).
    Hardlink,
    /// Always copy file bytes independently.
    Copy,
    /// Create a symlink (or an unprivileged NTFS directory junction on Windows).
    Symlink,
}

impl LinkMode {
    /// Return the canonical lowercase string representation of this mode.
    ///
    /// ```
    /// use vibe_reflink::LinkMode;
    ///
    /// assert_eq!(LinkMode::Auto.as_str(), "auto");
    /// assert_eq!(LinkMode::Symlink.as_str(), "symlink");
    /// ```
    #[must_use]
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

impl fmt::Display for LinkMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LinkMode {
    type Err = LinkError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "reflink" => Ok(Self::Reflink),
            "hardlink" => Ok(Self::Hardlink),
            "copy" => Ok(Self::Copy),
            "symlink" => Ok(Self::Symlink),
            _ => Err(LinkError::InvalidLinkMode {
                value: s.to_owned(),
            }),
        }
    }
}

/// Configuration controlling [`crate::link_file`] and [`crate::link_tree`].
///
/// ```
/// use vibe_reflink::{LinkMode, LinkOptions};
///
/// let opts = LinkOptions::default().with_mode(LinkMode::Copy);
/// assert_eq!(opts.mode, LinkMode::Copy);
/// assert!(opts.preserve_mtime);
/// assert!(!opts.force_overwrite);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub struct LinkOptions {
    /// Linking strategy to execute.
    pub mode: LinkMode,
    /// Preserve source modification time on cloned/copied outputs.
    pub preserve_mtime: bool,
    /// Mark source files read-only when creating hardlinks (CAS protection).
    pub readonly_hardlink_source: bool,
    /// Replace an existing destination entry instead of failing with [`LinkError::DestinationExists`].
    pub force_overwrite: bool,
    /// Skip source entries that vanish (`NotFound`) mid-operation instead of failing.
    pub tolerate_vanished: bool,
}

impl Default for LinkOptions {
    fn default() -> Self {
        Self {
            mode: LinkMode::Auto,
            preserve_mtime: true,
            readonly_hardlink_source: false,
            force_overwrite: false,
            tolerate_vanished: false,
        }
    }
}

impl LinkOptions {
    /// Construct options using `mode` with sensible defaults for all other flags.
    ///
    /// ```
    /// use vibe_reflink::{LinkMode, LinkOptions};
    ///
    /// let opts = LinkOptions::with_link_mode(LinkMode::Reflink);
    /// assert_eq!(opts.mode, LinkMode::Reflink);
    /// ```
    #[must_use]
    pub const fn with_link_mode(mode: LinkMode) -> Self {
        Self {
            mode,
            preserve_mtime: true,
            readonly_hardlink_source: false,
            force_overwrite: false,
            tolerate_vanished: false,
        }
    }

    /// Return a copy of `self` with `mode` updated.
    ///
    /// ```
    /// use vibe_reflink::{LinkMode, LinkOptions};
    ///
    /// let opts = LinkOptions::default().with_mode(LinkMode::Hardlink);
    /// assert_eq!(opts.mode, LinkMode::Hardlink);
    /// ```
    #[must_use]
    pub const fn with_mode(mut self, mode: LinkMode) -> Self {
        self.mode = mode;
        self
    }

    /// Return a copy of `self` with `force_overwrite` updated.
    ///
    /// ```
    /// use vibe_reflink::LinkOptions;
    ///
    /// let opts = LinkOptions::default().with_force_overwrite(true);
    /// assert!(opts.force_overwrite);
    /// ```
    #[must_use]
    pub const fn with_force_overwrite(mut self, force_overwrite: bool) -> Self {
        self.force_overwrite = force_overwrite;
        self
    }

    /// Return a copy of `self` with `tolerate_vanished` updated.
    ///
    /// ```
    /// use vibe_reflink::LinkOptions;
    ///
    /// let opts = LinkOptions::default().with_tolerate_vanished(true);
    /// assert!(opts.tolerate_vanished);
    /// ```
    #[must_use]
    pub const fn with_tolerate_vanished(mut self, tolerate_vanished: bool) -> Self {
        self.tolerate_vanished = tolerate_vanished;
        self
    }
}

/// Summary counters returned by [`crate::link_file`] and [`crate::link_tree`].
///
/// ```
/// use vibe_reflink::CopyStats;
///
/// let mut total = CopyStats::default();
/// total.merge(CopyStats {
///     files: 1,
///     bytes: 128,
///     reflinked_files: 1,
///     ..CopyStats::default()
/// });
/// assert_eq!(total.files, 1);
/// assert_eq!(total.bytes, 128);
/// assert_eq!(total.reflinked_files, 1);
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub struct CopyStats {
    /// Total regular files materialized (`reflinked_files + hardlinked_files + copied_files`).
    pub files: u64,
    /// Total logical bytes across materialized regular files.
    pub bytes: u64,
    /// Files materialized via copy-on-write reflink.
    pub reflinked_files: u64,
    /// Files materialized via filesystem hardlink.
    pub hardlinked_files: u64,
    /// Files materialized via full byte copy.
    pub copied_files: u64,
    /// Symlink or Windows directory-junction entries created or preserved.
    pub symlinked_entries: u64,
    /// Source entries skipped because they vanished while `tolerate_vanished` was enabled.
    pub skipped: u64,
}

impl CopyStats {
    /// Accumulate counters from `other` into `self`.
    ///
    /// ```
    /// use vibe_reflink::CopyStats;
    ///
    /// let mut a = CopyStats { files: 2, bytes: 10, copied_files: 2, ..CopyStats::default() };
    /// let b = CopyStats { files: 1, bytes: 5, reflinked_files: 1, ..CopyStats::default() };
    /// a.merge(b);
    /// assert_eq!(a.files, 3);
    /// assert_eq!(a.bytes, 15);
    /// assert_eq!(a.copied_files, 2);
    /// assert_eq!(a.reflinked_files, 1);
    /// ```
    pub fn merge(&mut self, other: Self) {
        self.files = self.files.saturating_add(other.files);
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.reflinked_files = self.reflinked_files.saturating_add(other.reflinked_files);
        self.hardlinked_files = self.hardlinked_files.saturating_add(other.hardlinked_files);
        self.copied_files = self.copied_files.saturating_add(other.copied_files);
        self.symlinked_entries = self
            .symlinked_entries
            .saturating_add(other.symlinked_entries);
        self.skipped = self.skipped.saturating_add(other.skipped);
    }
}

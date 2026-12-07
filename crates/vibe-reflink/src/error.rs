//! Error types for `vibe-reflink`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::io;
use std::path::PathBuf;

/// Errors returned by cross-OS linking, reflink, junction, and volume operations.
///
/// ```
/// use std::str::FromStr;
/// use vibe_reflink::{LinkError, LinkMode};
///
/// let err = LinkMode::from_str("bogus").unwrap_err();
/// assert!(matches!(err, LinkError::InvalidLinkMode { .. }));
/// ```
#[derive(Debug, thiserror::Error)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub enum LinkError {
    /// Underlying filesystem I/O failure tied to a specific path.
    #[error(
        "filesystem I/O error at `{path}`: {source}; check path permissions and disk space (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    Io {
        /// Path where the I/O failure occurred.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: io::Error,
    },

    /// Strict [`crate::LinkMode::Reflink`] was requested on a volume or platform
    /// that does not support copy-on-write cloning.
    #[error(
        "reflink unsupported from `{src}` to `{dst}`: {reason}; use `auto`, `hardlink`, `copy`, or `symlink` mode or place both paths on a CoW volume (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    ReflinkUnsupported {
        /// Source file path.
        src: PathBuf,
        /// Destination file path.
        dst: PathBuf,
        /// Reason reported by the OS or capability probe.
        reason: String,
    },

    /// Operation requires both paths to reside on the same volume/filesystem.
    #[error(
        "source `{src}` and destination `{dst}` are on different volumes; place both on the same filesystem or switch to `auto`, `copy`, or `symlink` mode (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    CrossVolume {
        /// Source path.
        src: PathBuf,
        /// Destination path.
        dst: PathBuf,
    },

    /// Destination already exists and `force_overwrite` was `false`.
    #[error(
        "destination `{path}` already exists; remove the destination first or enable `force_overwrite` (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    DestinationExists {
        /// Existing destination path.
        path: PathBuf,
    },

    /// A resolved destination path escapes the allowed destination root.
    #[error(
        "path `{target}` escapes destination root `{root}`; remove escaping `..` segments or symlinks before retrying (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    PathEscape {
        /// Allowed destination root.
        root: PathBuf,
        /// Candidate path that resolved outside `root`.
        target: PathBuf,
    },

    /// Unrecognized [`crate::LinkMode`] string.
    #[error(
        "invalid link mode `{value}`; choose one of `auto`, `reflink`, `hardlink`, `copy`, or `symlink` (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    InvalidLinkMode {
        /// Raw input value.
        value: String,
    },

    /// Source or target path is invalid for the requested linking operation.
    #[error(
        "invalid target `{path}`: {reason}; supply a valid local path for this operation (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    InvalidTarget {
        /// Offending path.
        path: PathBuf,
        /// Explanation of why the path cannot be used.
        reason: String,
    },

    /// Requested linking primitive is not supported on this platform.
    #[error(
        "operation `{operation}` is not supported on this platform; fall back to `copy` mode (spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW)"
    )]
    UnsupportedPlatform {
        /// Name of the unsupported operation.
        operation: &'static str,
    },
}

impl LinkError {
    /// Construct an [`LinkError::Io`] attached to `path`.
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

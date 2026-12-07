//! Typed error surface for `vibe-wt`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS");

use std::io;
use std::path::PathBuf;

/// Result alias using [`WtError`].
pub type WtResult<T> = Result<T, WtError>;

/// Errors returned by `vibe-wt` worktree, git plumbing, config, slot, hydration,
/// and shell operations.
///
/// ```
/// use vibe_wt::error::WtError;
///
/// let err = WtError::ApprovalWildcardRejected {
///     repo_key: "*".to_owned(),
/// };
/// assert!(err.to_string().contains("PROP-074#OVERRIDE-CONTROLS"));
/// ```
#[derive(Debug, thiserror::Error)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS")]
pub enum WtError {
    /// Underlying filesystem I/O failure tied to a specific path.
    #[error(
        "filesystem I/O error at `{path}`: {source}; check permissions, path validity, and free disk space (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    Io {
        /// Path where the I/O failure occurred.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: io::Error,
    },

    /// A `git` subprocess failed with a non-zero exit status.
    #[error(
        "git command `git {args}` failed (exit {code:?}): {stderr}; inspect repository state or re-run the git command directly (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    Git {
        /// Space-joined git argument summary.
        args: String,
        /// Captured stderr output from git.
        stderr: String,
        /// Exit code if terminated normally.
        code: Option<i32>,
    },

    /// A bounded `git` subprocess exceeded its configured timeout.
    #[error(
        "git command `git {args}` timed out after {timeout_secs}s; check remote connectivity or retry with a reachable remote (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    GitTimeout {
        /// Space-joined git argument summary.
        args: String,
        /// Timeout duration in seconds.
        timeout_secs: u64,
    },

    /// Directory is not inside a Git repository or bare Git directory.
    #[error(
        "`{path}` is not a git repository; run from inside a git clone, worktree, or bare repository (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    NotAGitRepo {
        /// Starting path probed for repository discovery.
        path: PathBuf,
    },

    /// Supplied branch or ref name failed safety validation.
    #[error(
        "invalid branch name `{name}`: {reason}; supply a non-empty git branch name that does not start with `-` (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    InvalidBranchName {
        /// Offending branch name.
        name: String,
        /// Reason the branch name was rejected.
        reason: String,
    },

    /// Failed to parse a TOML configuration, approval, slot state, or registry file.
    #[error(
        "failed to parse `{path}`: {message}; fix the TOML syntax or remove the malformed file (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    ConfigParse {
        /// Path or virtual label of the malformed TOML document.
        path: PathBuf,
        /// Parser error message.
        message: String,
    },

    /// Failed to serialize a TOML configuration, approval, slot state, or registry file.
    #[error(
        "failed to serialize `{path}`: {message}; verify all configured values are valid TOML (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    ConfigSerialize {
        /// Target path being serialized.
        path: PathBuf,
        /// Serializer error message.
        message: String,
    },

    /// Attempted to persist a wildcard (`*`) repository key in `approvals.toml`.
    #[error(
        "refused to persist wildcard approval key `{repo_key}`; approve an exact repository key instead of `*` (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    ApprovalWildcardRejected {
        /// Offending repository key containing `*`.
        repo_key: String,
    },

    /// Candidate worktree path overlaps `git_common_dir` or an existing worktree.
    #[error(
        "worktree path `{candidate}` overlaps `{existing}`; choose a disjoint destination path (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    PathOverlap {
        /// Proposed worktree path.
        candidate: PathBuf,
        /// Existing protected or worktree path.
        existing: PathBuf,
    },

    /// File/tree linking error propagated from `vibe-reflink`.
    #[error(
        "hydration link failure: {0}; check target filesystem capabilities or override `mode` in `.vwt.toml` (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    Link(#[from] vibe_reflink::LinkError),

    /// Failed to acquire or release the exclusive slot allocator lock file.
    #[error(
        "slot lock error at `{path}`: {source}; ensure no stale process holds the lock and the directory is writable (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    SlotLock {
        /// Path of the lock file.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: io::Error,
    },

    /// Caller provided an invalid parameter value (such as shell name or command identifier).
    #[error(
        "invalid `{field}`: {reason}; supply a valid value matching the documented contract (spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS)"
    )]
    InvalidInput {
        /// Name of the offending parameter.
        field: String,
        /// Explanation of why the value was rejected.
        reason: String,
    },
}

impl WtError {
    /// Construct a [`WtError::Io`] attached to `path`.
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

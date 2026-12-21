#![deny(unsafe_code)]
//! Typed error surface for `vibe-wt`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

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
/// assert!(err.to_string().contains("PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"));
///
/// let err = WtError::LivingChildren {
///     target: "billing".into(),
///     children: "`billing-api`, `billing-ui`".into(),
///     reparent_to: "main".into(),
/// };
/// assert!(err.to_string().contains("living children (`billing-api`, `billing-ui`)"));
/// ```
#[derive(Debug, thiserror::Error)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum WtError {
    #[error("index merge conflict: {report}")]
    IndexMergeConflict {
        report: Box<crate::git_client::IndexMergeReport>,
    },
    #[error("Git index is locked at {path}; wait for the other Git operation to finish")]
    GitIndexLocked { path: PathBuf },
    #[error(
        "Nothing committed; index unchanged: immediate accept outside a terminal requires an explicit commit message; add -m \"<message>\" or run in a terminal"
    )]
    AcceptMessageRequired,
    /// A cooperating process holds the permanent worktree lock.
    #[error(
        "cannot use or modify worktree `{worktree}`: currently leased by agent `{agent}` (pid {pid}, since {since}); {remedy} (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES)"
    )]
    WorktreeLeased {
        worktree: String,
        agent: String,
        pid: u32,
        since: String,
        remedy: String,
    },
    /// Removing the donor would break links in surviving checkouts.
    #[error(
        "cannot remove worktree `{target}`: surviving worktrees hold symlinks into it ({borrowers}); re-hydrate the borrowers first: {remedy} (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES)"
    )]
    IncomingSymlinkBorrowers {
        target: String,
        borrowers: String,
        remedy: String,
    },

    /// A requested capability was not included in this build.
    #[error(
        "{action} unavailable: {feature}; fix: {hint} (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    FeatureUnavailable {
        /// Capability or Cargo feature name.
        feature: &'static str,
        /// Operation requiring the capability.
        action: &'static str,
        /// A concrete alternative or build instruction.
        hint: &'static str,
    },
    /// Underlying filesystem I/O failure tied to a specific path.
    #[error(
        "filesystem I/O error at `{path}`: {source}; check permissions, path validity, and free disk space (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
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
        "git command `git {args}` failed (exit {code:?}): {stderr}; inspect repository state or re-run the git command directly (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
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
        "git command `git {args}` timed out after {timeout_secs}s; check remote connectivity or retry with a reachable remote (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    GitTimeout {
        /// Space-joined git argument summary.
        args: String,
        /// Timeout duration in seconds.
        timeout_secs: u64,
    },

    /// Directory is not inside a Git repository or bare Git directory.
    #[error(
        "`{path}` is not a git repository; run from inside a git clone, worktree, or bare repository (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    NotAGitRepo {
        /// Starting path probed for repository discovery.
        path: PathBuf,
    },

    /// Supplied branch or ref name failed safety validation.
    #[error(
        "invalid branch name `{name}`: {reason}; supply a non-empty git branch name that does not start with `-` (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    InvalidBranchName {
        /// Offending branch name.
        name: String,
        /// Reason the branch name was rejected.
        reason: String,
    },

    /// Attempted to remove a parent worktree that still has living child worktrees.
    #[error(
        "cannot remove `{target}` because it has living children ({children}); pass `--reparent` to attach them to `{reparent_to}`, or `--recursive` to remove the whole subtree (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY)"
    )]
    LivingChildren {
        /// Branch name (or path) of the parent worktree being removed.
        target: String,
        /// Comma-separated backticked living child branch names (or paths when detached).
        children: String,
        /// Surviving ancestor branch (or path) `--reparent` will attach children to.
        reparent_to: String,
    },

    /// Failed to parse a TOML configuration, approval, slot state, or registry file.
    #[error(
        "failed to parse `{path}`: {message}; fix the TOML syntax or remove the malformed file (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    ConfigParse {
        /// Path or virtual label of the malformed TOML document.
        path: PathBuf,
        /// Parser error message.
        message: String,
    },

    /// Failed to serialize a TOML configuration, approval, slot state, or registry file.
    #[error(
        "failed to serialize `{path}`: {message}; verify all configured values are valid TOML (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    ConfigSerialize {
        /// Target path being serialized.
        path: PathBuf,
        /// Serializer error message.
        message: String,
    },

    /// Attempted to persist a wildcard (`*`) repository key in `approvals.toml`.
    #[error(
        "refused to persist wildcard approval key `{repo_key}`; approve an exact repository key instead of `*` (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    ApprovalWildcardRejected {
        /// Offending repository key containing `*`.
        repo_key: String,
    },

    /// Candidate worktree path overlaps `git_common_dir` or an existing worktree.
    #[error(
        "worktree path `{candidate}` overlaps `{existing}`; choose a disjoint destination path (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    PathOverlap {
        /// Proposed worktree path.
        candidate: PathBuf,
        /// Existing protected or worktree path.
        existing: PathBuf,
    },

    /// File/tree linking error propagated from `vibe-reflink`.
    #[error(
        "hydration link failure: {0}; check target filesystem capabilities or override `mode` in `.vwt.toml` (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    Link(#[from] vibe_reflink::LinkError),

    /// Failed to acquire or release the exclusive slot allocator lock file.
    #[error(
        "slot lock error at `{path}`: {source}; ensure no stale process holds the lock and the directory is writable (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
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
        "invalid `{field}`: {reason}; supply a valid value matching the documented contract (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    InvalidInput {
        /// Name of the offending parameter.
        field: String,
        /// Explanation of why the value was rejected.
        reason: String,
    },

    /// One or more repository-defined hooks have not been approved.
    #[error(
        "unapproved {phase} hook configuration for `{repo_key}` ({commands:?}); approve via `vwt hooks approve` or pass `--yes` for an ephemeral one-shot run (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    HookApprovalRequired {
        /// Exact repository key (`git-common-dir`).
        repo_key: String,
        /// Lifecycle phase containing unapproved commands.
        phase: String,
        /// Raw command templates requiring approval.
        commands: Vec<String>,
    },

    /// An approved lifecycle hook exited with a non-zero status.
    #[error(
        "{phase} hook `{command}` failed (exit {code:?}); inspect hook stderr output and repository configuration (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    HookFailed {
        /// Lifecycle phase that failed.
        phase: String,
        /// Rendered hook command string.
        command: String,
        /// Exit status code if terminated normally.
        code: Option<i32>,
    },

    /// An unconditional worktree removal or mutation safety gate refused the operation.
    #[error(
        "safety gate `{gate}` refused operation on `{path}`: {reason}; resolve the condition before retrying (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    SafetyGate {
        /// Name of the safety gate that triggered.
        gate: String,
        /// Path of the protected worktree.
        path: PathBuf,
        /// Detailed explanation of the protection rule.
        reason: String,
    },

    /// Worktree contains uncommitted modifications or untracked files.
    #[error(
        "worktree `{path}` has uncommitted changes ({detail}); commit or stash changes, or pass `--force` to record a `refs/vwt/backup/<branch>` safety commit (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    DirtyWorktree {
        /// Path of the dirty worktree.
        path: PathBuf,
        /// Summary of dirty entries.
        detail: String,
    },

    /// A `vwt merge` precondition failed before advancing the target branch.
    #[error(
        "merge precondition failed: {reason}; resolve repository state and retry `vwt merge` (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    MergePrecondition {
        /// Explanation of the failed precondition.
        reason: String,
    },

    /// Syncing the target worktree after CAS branch advance failed and rollback was attempted.
    #[error(
        "failed to sync target worktree for `{target}` after advancing from {old_oid} (rollback_ok={rollback_ok}): {detail}; inspect `git status` in the target worktree (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    TargetSyncFailed {
        /// Target branch name.
        target: String,
        /// Previous target commit OID before advance.
        old_oid: String,
        /// Whether the CAS rollback to `old_oid` succeeded.
        rollback_ok: bool,
        /// Captured git stderr detail.
        detail: String,
    },

    /// Requested worktree or branch target could not be resolved.
    #[error(
        "no open worktree or local branch matches `{query}`; run `vwt list` to inspect open worktrees, or `vwt switch -c <branch>` to create a new branch worktree (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    WorktreeNotFound {
        /// User-supplied branch or path query.
        query: String,
    },
    /// A branch exists but has no checkout.
    #[error(
        "branch `{branch}` exists locally, but has no open worktree folder; run `vwt switch {branch}` to open a folder for it, `git branch -d {branch}` (or `git branch -D {branch}`) to delete the branch, or `vwt list` to inspect open worktrees (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES)"
    )]
    BranchNotCheckedOut { branch: String },
    /// An existing checkout occupies the computed destination.
    #[error("cannot open `{requested_branch}` at `{path}` because that folder overlaps an active worktree currently on `{}`; run `vwt switch {requested_branch} --path <dir>` to open `{requested_branch}` elsewhere, or `vwt relocate {path} --reapply-template` to relocate the existing folder (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES)", occupant_branch.as_deref().unwrap_or("detached HEAD"))]
    WorktreePathOccupied {
        requested_branch: String,
        path: PathBuf,
        occupant_branch: Option<String>,
    },

    /// Requested `-` shorthand without any recorded previous worktree.
    #[error(
        "no previous worktree recorded for `-`; switch between at least two worktrees first (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    NoSwitchHistory,

    /// Failed to acquire or release the single-drain trash lock.
    #[error(
        "trash drain lock error at `{path}`: {source}; retry or run `vwt internal _drain-trash` manually (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    TrashLock {
        /// Path to `<common>/vwt/trash.lock`.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: io::Error,
    },

    /// A direct `-x`/`--execute` or `for-each` child command exited non-zero.
    #[error(
        "command `{command}` exited with status {code:?}; inspect child command output for details (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)"
    )]
    CommandExit {
        /// Program name that was executed.
        command: String,
        /// Child process exit status code.
        code: Option<i32>,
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

impl WtError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::GitIndexLocked { .. } => 73,
            Self::CommandExit { code, .. } => code.unwrap_or(1),
            _ => 1,
        }
    }
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::AcceptMessageRequired => "accept-message-required",
            Self::GitIndexLocked { .. } => "git-index-locked",
            Self::IndexMergeConflict { .. } => "index-merge-conflict",
            _ => "wt-error",
        }
    }
}

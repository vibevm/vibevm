//! Errors emitted by declarative `wrapper` steps and the `applications/runners.toml`
//! receipt ledger (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use specmark::spec;
use thiserror::Error;

/// Failures while staging a wrapper launcher or persisting `applications/runners.toml`
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::{AppError, RunnerError};
///
/// let err: AppError = RunnerError::Emit {
///     step: "wrap".into(),
///     reason: "missing target".into(),
/// }
/// .into();
/// assert_eq!(err.code(), "runner_emit_failed");
/// assert!(err.to_string().contains("PROP-059#launcher-runtime"));
/// ```
#[derive(Debug, Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub enum RunnerError {
    /// Emitting a native `exe-runner` binary or managed launcher script failed.
    #[error(
        "wrapper step `{step}` failed to emit launcher: {reason} \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: verify the wrapper target, icon, and output path)"
    )]
    Emit { step: String, reason: String },
    /// A wrapper step output or relative path attempted to escape `$VIBE_OUT`.
    #[error(
        "wrapper step `{step}` path is unsafe: {reason} \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: keep wrapper outputs and relative paths contained inside $VIBE_OUT)"
    )]
    UnsafePath { step: String, reason: String },
    /// `applications/runners.toml` could not be parsed or failed schema validation.
    #[error(
        "runner receipt ledger `{path}` is invalid: {reason} \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: repair or remove `{path}` and reinstall the affected application)"
    )]
    ReceiptInvalid { path: String, reason: String },
    /// Reading or atomically writing `applications/runners.toml` failed.
    #[error(
        "{action} runner receipt ledger `{path}` failed: {source} \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: check that the settings directory is writable and has free space)"
    )]
    ReceiptIo {
        action: &'static str,
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Writing, creating, or removing a system-scope launcher or CLI path was
    /// refused by operating-system permissions (`PROP-059#launcher-runtime`).
    #[error(
        "permission denied for system launcher path `{path}` \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: run from an elevated shell to manage machine-wide launchers, or pass `--no-system-launcher`)"
    )]
    SystemPermissionDenied { path: String },
    /// Removing an exported launcher or system CLI path failed with a non-permission I/O error.
    #[error(
        "removing exported launcher path `{path}` failed: {reason} \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: verify permissions on `{path}` or retry from an elevated shell)"
    )]
    SystemRemovalFailed { path: String, reason: String },
    /// A launcher path is occupied by a file not managed by vibe.
    #[error(
        "launcher `{path}` is not managed by vibe: {reason} \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: remove or rename the foreign file, or convert only vibe-managed launchers)"
    )]
    ForeignLauncher { path: String, reason: String },
    /// A managed launcher file was modified on disk after its receipt digest was recorded.
    #[error(
        "launcher `{path}` was modified outside vibe \
         (recorded sha256 `{expected_sha256}`, live sha256 `{actual_sha256}`) \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: inspect local edits on `{path}` and re-run with `--force` to overwrite)"
    )]
    ModifiedLauncher {
        path: String,
        expected_sha256: String,
        actual_sha256: String,
    },
    /// The requested launcher path does not exist.
    #[error(
        "launcher `{path}` does not exist \
         (violates spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime; \
          fix: verify the launcher path or package name and retry)"
    )]
    NotFound { path: String },
}

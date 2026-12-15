//! Always-on JSONL audit log for git commands executed by `vibe-wt`.
//!
//! Records every git subprocess call to `<git-common-dir>/vwt/logs/commands.jsonl`,
//! creating directories lazily on first write and auto-rotating to `.old` at 1 MiB.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{WtError, WtResult};

pub(crate) fn is_preview() -> bool {
    PREVIEW.get()
}
pub(crate) fn preview_hooks_dir() -> Option<PathBuf> {
    PREVIEW_HOOKS_DIR.with(|p| p.borrow().clone())
}
thread_local! {
static PREVIEW_HOOKS_DIR:std::cell::RefCell<Option<PathBuf>>=const{std::cell::RefCell::new(None)};
    static PREVIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Suppress audit and discovery writes while running read-only inspection on this thread.
/// Restores the caller's policy for nested calls and on unwind; callers must not
/// perform explicit mutations inside the closure.
///
/// ```
/// use vibe_wt::git::audit::{without_preview_writes, AuditEntry, CommandAuditLog};
/// let dir = tempfile::tempdir().unwrap();
/// let log = CommandAuditLog::new(dir.path());
/// let entry = AuditEntry::new("/repo", &["status"], Some(0), 0, false);
/// without_preview_writes(|| without_preview_writes(|| log.record(&entry))).unwrap();
/// assert!(!log.path().exists());
/// log.record(&entry).unwrap();
/// assert!(log.path().exists());
/// ```
pub fn without_preview_writes<T>(f: impl FnOnce() -> WtResult<T>) -> WtResult<T> {
    if is_preview() {
        return f();
    }
    let guard_dir = tempfile::tempdir().map_err(|e| WtError::io(std::env::temp_dir(), e))?;
    PREVIEW_HOOKS_DIR.set(Some(guard_dir.path().to_owned()));
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            PREVIEW_HOOKS_DIR.set(None);
            PREVIEW.set(self.0);
        }
    }
    let _restore = Restore(PREVIEW.replace(true));
    f()
}

/// Default rotation threshold for `commands.jsonl` (1 MiB).
pub const AUDIT_ROTATE_BYTES: u64 = 1024 * 1024;

/// Single JSONL audit record written for a `git` subprocess invocation.
///
/// ```
/// use vibe_wt::git::audit::AuditEntry;
///
/// let entry = AuditEntry::new("/repo", &["status"], Some(0), 12, false);
/// assert_eq!(entry.exit_code, Some(0));
/// assert_eq!(entry.args, vec!["status".to_owned()]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct AuditEntry {
    /// Epoch timestamp in milliseconds when the command finished.
    pub ts_ms: u128,
    /// Working directory where the command was executed.
    pub cwd: String,
    /// Arguments passed to `git`.
    pub args: Vec<String>,
    /// Process exit code, or `None` if terminated by signal/timeout.
    pub exit_code: Option<i32>,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u128,
    /// Whether the subprocess was terminated due to timeout.
    pub timed_out: bool,
}

impl AuditEntry {
    /// Construct an [`AuditEntry`] stamped with the current epoch millisecond.
    ///
    /// ```
    /// use vibe_wt::git::audit::AuditEntry;
    ///
    /// let entry = AuditEntry::new("/tmp", &["rev-parse", "HEAD"], Some(0), 5, false);
    /// assert!(!entry.timed_out);
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn new(
        cwd: impl Into<String>,
        args: &[&str],
        exit_code: Option<i32>,
        duration_ms: u128,
        timed_out: bool,
    ) -> Self {
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        Self {
            ts_ms,
            cwd: cwd.into(),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            exit_code,
            duration_ms,
            timed_out,
        }
    }
}

/// Append-only rotating JSONL command audit log.
///
/// ```
/// use vibe_wt::git::audit::{AuditEntry, CommandAuditLog};
///
/// let dir = tempfile::tempdir().unwrap();
/// let log = CommandAuditLog::new(dir.path());
/// assert!(!log.path().exists());
/// log.record(&AuditEntry::new("/repo", &["status"], Some(0), 3, false))
///     .unwrap();
/// assert!(log.path().exists());
/// ```
#[derive(Debug, Clone)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct CommandAuditLog {
    path: PathBuf,
    max_bytes: u64,
}

impl CommandAuditLog {
    /// Create a lazy audit logger at `<git_common_dir>/vwt/logs/commands.jsonl`
    /// with the default 1 MiB rotation threshold.
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::git::audit::CommandAuditLog;
    ///
    /// let log = CommandAuditLog::new(Path::new("/repo/.git"));
    /// assert!(log.path().ends_with("vwt/logs/commands.jsonl"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn new(git_common_dir: &Path) -> Self {
        Self {
            path: git_common_dir
                .join("vwt")
                .join("logs")
                .join("commands.jsonl"),
            max_bytes: AUDIT_ROTATE_BYTES,
        }
    }

    /// Create an audit logger targeting a custom file path and byte limit.
    ///
    /// ```
    /// use vibe_wt::git::audit::{AuditEntry, CommandAuditLog};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let log = CommandAuditLog::with_path_and_limit(dir.path().join("cmd.jsonl"), 64);
    /// log.record(&AuditEntry::new("/a", &["status"], Some(0), 1, false)).unwrap();
    /// log.record(&AuditEntry::new("/a", &["status"], Some(0), 2, false)).unwrap();
    /// assert!(log.rotated_path().exists());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn with_path_and_limit(path: PathBuf, max_bytes: u64) -> Self {
        Self { path, max_bytes }
    }

    /// Return the active JSONL log file path.
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::git::audit::CommandAuditLog;
    ///
    /// let log = CommandAuditLog::new(Path::new("/repo/.git"));
    /// assert_eq!(log.path(), Path::new("/repo/.git/vwt/logs/commands.jsonl"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Return the path used when the active log rotates (`<path>.old`).
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::git::audit::CommandAuditLog;
    ///
    /// let log = CommandAuditLog::new(Path::new("/repo/.git"));
    /// assert_eq!(
    ///     log.rotated_path(),
    ///     Path::new("/repo/.git/vwt/logs/commands.jsonl.old")
    /// );
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn rotated_path(&self) -> PathBuf {
        let mut os = self.path.as_os_str().to_os_string();
        os.push(".old");
        PathBuf::from(os)
    }

    /// Append a single [`AuditEntry`] to the log, rotating to `.old` if the
    /// existing file has reached the configured size limit.
    ///
    /// ```
    /// use vibe_wt::git::audit::{AuditEntry, CommandAuditLog};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let log = CommandAuditLog::new(dir.path());
    /// log.record(&AuditEntry::new("/repo", &["fetch"], Some(0), 20, false))
    ///     .unwrap();
    /// let content = std::fs::read_to_string(log.path()).unwrap();
    /// assert!(content.contains("\"fetch\""));
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn record(&self, entry: &AuditEntry) -> WtResult<()> {
        if PREVIEW.get() {
            return Ok(());
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
        }

        if let Ok(meta) = fs::metadata(&self.path)
            && meta.len() >= self.max_bytes
        {
            let rotated = self.rotated_path();
            let _ = fs::rename(&self.path, &rotated);
        }

        let mut line = serde_json::to_string(entry).map_err(|err| WtError::ConfigSerialize {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        line.push('\n');

        let mut file = open_private_append(&self.path)?;
        file.write_all(line.as_bytes())
            .map_err(|err| WtError::io(&self.path, err))?;
        Ok(())
    }
}

fn open_private_append(path: &Path) -> WtResult<fs::File> {
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map_err(|err| WtError::io(path, err))
}

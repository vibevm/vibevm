//! Low-level `git` subprocess execution, path canonicalization, and ref safety helpers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{WtError, WtResult};
use crate::git::audit::{AuditEntry, CommandAuditLog};

/// Git environment variables scrubbed before spawning `git` inside a target worktree.
pub const INHERITED_GIT_PATH_VARS: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
];

/// Raw captured output from a `git` subprocess.
///
/// ```
/// use vibe_wt::git::GitCommandOutput;
///
/// let out = GitCommandOutput {
///     status_code: Some(0),
///     stdout: b"main\n".to_vec(),
///     stderr: Vec::new(),
///     success: true,
/// };
/// assert_eq!(out.stdout_trimmed(), "main");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct GitCommandOutput {
    /// Exit status code, or `None` if terminated by signal.
    pub status_code: Option<i32>,
    /// Captured standard output bytes.
    pub stdout: Vec<u8>,
    /// Captured standard error bytes.
    pub stderr: Vec<u8>,
    /// Whether the subprocess exited with status 0.
    pub success: bool,
}

impl GitCommandOutput {
    /// Decode stdout as lossy UTF-8 and trim trailing/leading whitespace.
    ///
    /// ```
    /// use vibe_wt::git::GitCommandOutput;
    ///
    /// let out = GitCommandOutput {
    ///     status_code: Some(0),
    ///     stdout: b"  abc123 \n".to_vec(),
    ///     stderr: Vec::new(),
    ///     success: true,
    /// };
    /// assert_eq!(out.stdout_trimmed(), "abc123");
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn stdout_trimmed(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_owned()
    }
}

/// Strip Windows `\\?\` verbatim disk prefixes (`\\?\C:\foo` -> `C:\foo`) and
/// verbatim UNC prefixes (`\\?\UNC\srv\share` -> `\\srv\share`).
///
/// ```
/// use std::path::Path;
/// use vibe_wt::git::strip_verbatim_prefix;
///
/// assert_eq!(strip_verbatim_prefix(Path::new(r"\\?\C:\work\repo")), Path::new(r"C:\work\repo"));
/// assert_eq!(strip_verbatim_prefix(Path::new("/tmp/repo")), Path::new("/tmp/repo"));
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Canonicalize `path` even when leaf components do not yet exist by
/// canonicalizing the longest existing ancestor and re-appending remaining
/// components, stripping any Windows `\\?\` verbatim disk prefix.
///
/// ```
/// use vibe_wt::git::canonicalize_with_parents;
///
/// let dir = tempfile::tempdir().unwrap();
/// let future = dir.path().join("new-wt").join("nested");
/// let resolved = canonicalize_with_parents(&future);
/// assert!(resolved.ends_with("new-wt/nested"));
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn canonicalize_with_parents(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return strip_verbatim_prefix(&canon);
    }
    let mut existing = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if !existing.pop() {
            break;
        }
    }
    let mut base = if existing.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        fs::canonicalize(&existing)
            .map(|p| strip_verbatim_prefix(&p))
            .unwrap_or_else(|_| strip_verbatim_prefix(&existing))
    };
    for part in tail.into_iter().rev() {
        base.push(part);
    }
    normalize_lexical(&base)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Validate a user-supplied branch name before passing it to `git`.
///
/// ```
/// use vibe_wt::git::validate_branch_name;
///
/// assert!(validate_branch_name("feat/login").is_ok());
/// assert!(validate_branch_name("-bad-flag").is_err());
/// assert!(validate_branch_name("").is_err());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn validate_branch_name(name: &str) -> WtResult<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(WtError::InvalidBranchName {
            name: name.to_owned(),
            reason: "branch name must not be empty".to_owned(),
        });
    }
    if trimmed.starts_with('-') {
        return Err(WtError::InvalidBranchName {
            name: name.to_owned(),
            reason: "branch name must not start with `-`".to_owned(),
        });
    }
    if trimmed.contains('\0') || trimmed.contains("..") || trimmed.contains("@{") {
        return Err(WtError::InvalidBranchName {
            name: name.to_owned(),
            reason: "branch name contains forbidden git ref sequence".to_owned(),
        });
    }
    Ok(())
}

/// Spawn `git` in `cwd` after scrubbing [`INHERITED_GIT_PATH_VARS`], applying
/// Windows `-c core.longpaths=true` when needed, and appending to `audit`.
///
/// ```
/// use vibe_wt::git::run_git;
///
/// let dir = tempfile::tempdir().unwrap();
/// let out = run_git(dir.path(), &["--version"], &[], None).unwrap();
/// assert!(out.success);
/// assert!(out.stdout_trimmed().starts_with("git version"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_git(
    cwd: &Path,
    args: &[&str],
    extra_env: &[(&str, &OsStr)],
    audit: Option<&CommandAuditLog>,
) -> WtResult<GitCommandOutput> {
    let start = Instant::now();
    let mut cmd = build_git_command(cwd, args, extra_env);
    let output = cmd.output().map_err(|err| WtError::io(cwd, err))?;
    let res = GitCommandOutput {
        status_code: output.status.code(),
        stdout: output.stdout,
        stderr: output.stderr,
        success: output.status.success(),
    };
    if let Some(log) = audit {
        let _ = log.record(&AuditEntry::new(
            cwd.display().to_string(),
            args,
            res.status_code,
            start.elapsed().as_millis(),
            false,
        ));
    }
    Ok(res)
}

/// Spawn `git` with a hard wall-clock `timeout`, killing the child if it does
/// not finish in time and returning [`WtError::GitTimeout`].
///
/// ```
/// use std::time::Duration;
/// use vibe_wt::git::run_git_with_timeout;
///
/// let dir = tempfile::tempdir().unwrap();
/// let out = run_git_with_timeout(dir.path(), &["--version"], Duration::from_secs(5), &[], None).unwrap();
/// assert!(out.success);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_git_with_timeout(
    cwd: &Path,
    args: &[&str],
    timeout: Duration,
    extra_env: &[(&str, &OsStr)],
    audit: Option<&CommandAuditLog>,
) -> WtResult<GitCommandOutput> {
    let start = Instant::now();
    let mut cmd = build_git_command(cwd, args, extra_env);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|err| WtError::io(cwd, err))?;

    let stdout_handle = child.stdout.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(err) => {
                let _ = child.kill();
                return Err(WtError::io(cwd, err));
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    let Some(status) = status else {
        if let Some(log) = audit {
            let _ = log.record(&AuditEntry::new(
                cwd.display().to_string(),
                args,
                None,
                start.elapsed().as_millis(),
                true,
            ));
        }
        return Err(WtError::GitTimeout {
            args: args.join(" "),
            timeout_secs: timeout.as_secs(),
        });
    };

    let res = GitCommandOutput {
        status_code: status.code(),
        stdout,
        stderr,
        success: status.success(),
    };
    if let Some(log) = audit {
        let _ = log.record(&AuditEntry::new(
            cwd.display().to_string(),
            args,
            res.status_code,
            start.elapsed().as_millis(),
            false,
        ));
    }
    Ok(res)
}

fn build_git_command(cwd: &Path, args: &[&str], extra_env: &[(&str, &OsStr)]) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(cwd);
    for var in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        cmd.args(["-c", "core.longpaths=true"]);
    }
    cmd.args(args);
    cmd
}

/// Build safe `git worktree add` arguments including `-c branch.autoSetupMerge=simple`
/// and `--end-of-options` before user-supplied refs.
///
/// ```
/// use std::path::Path;
/// use vibe_wt::git::worktree_add_args;
///
/// let args = worktree_add_args(Path::new("/ws/feat"), "feat/x", Some("origin/main"), true).unwrap();
/// assert!(args.windows(2).any(|w| w == ["-c", "branch.autoSetupMerge=simple"]));
/// assert!(args.contains(&"--end-of-options".to_owned()));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn worktree_add_args(
    path: &Path,
    branch: &str,
    base: Option<&str>,
    create: bool,
) -> WtResult<Vec<String>> {
    validate_branch_name(branch)?;
    if let Some(base_ref) = base {
        validate_branch_name(base_ref)?;
    }
    let mut args = vec![
        "-c".to_owned(),
        "branch.autoSetupMerge=simple".to_owned(),
        "worktree".to_owned(),
        "add".to_owned(),
    ];
    if create {
        args.push("-b".to_owned());
        args.push(branch.to_owned());
        args.push("--end-of-options".to_owned());
        args.push(path.to_string_lossy().into_owned());
        if let Some(base_ref) = base {
            args.push(base_ref.to_owned());
        }
    } else {
        args.push("--end-of-options".to_owned());
        args.push(path.to_string_lossy().into_owned());
        args.push(branch.to_owned());
    }
    Ok(args)
}

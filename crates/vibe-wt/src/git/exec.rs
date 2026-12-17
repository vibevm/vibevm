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
    let filters = preview_filter_overrides(cwd, args, extra_env)?;
    let mut cmd = build_git_command(cwd, args, extra_env, &filters);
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
    let filters = preview_filter_overrides(cwd, args, extra_env)?;
    let mut cmd = build_git_command(cwd, args, extra_env, &filters);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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

fn build_git_command(
    cwd: &Path,
    args: &[&str],
    extra_env: &[(&str, &OsStr)],
    filters: &[String],
) -> Command {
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
    if crate::git::audit::is_preview() {
        cmd.env("GIT_OPTIONAL_LOCKS", "0").args([
            "--no-lazy-fetch",
            "-c",
            "protocol.allow=never",
            "-c",
            "core.fsmonitor=false",
        ]);
        if let Some(dir) = crate::git::audit::preview_hooks_dir() {
            cmd.arg("-c")
                .arg(format!("core.hooksPath={}", dir.display()));
        }
        cmd.args(filters);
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

use std::{collections::BTreeSet, io::Write};
fn invalid_filter() -> WtError {
    WtError::Git {
        args: "config --null --get-regexp filter".into(),
        stderr: "cannot verify external Git filters".into(),
        code: None,
    }
}
fn drivers(
    cwd: &Path,
    args: &[&str],
    env: &[(&str, &OsStr)],
    pattern: &str,
) -> WtResult<BTreeSet<String>> {
    let prefix = match args {
        ["--git-dir", _, ..] => &args[..2],
        [a, ..] if a.starts_with("--git-dir=") => &args[..1],
        _ => &[],
    };
    let out = build_git_command(cwd, prefix, env, &[])
        .args(["config", "--null", "--get-regexp", pattern])
        .output()
        .map_err(|e| WtError::io(cwd, e))?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(invalid_filter());
    }
    let mut set = BTreeSet::new();
    for rec in out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let n = rec
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(invalid_filter)?;
        let key = std::str::from_utf8(&rec[..n]).map_err(|_| invalid_filter())?;
        let (name, _) = key
            .strip_prefix("filter.")
            .and_then(|k| k.rsplit_once('.'))
            .ok_or_else(invalid_filter)?;
        if name.contains('=') || name.chars().any(char::is_control) {
            return Err(invalid_filter());
        }
        if n + 1 < rec.len() {
            set.insert(name.to_owned());
        }
    }
    Ok(set)
}
fn preview_filter_overrides(
    cwd: &Path,
    args: &[&str],
    extra_env: &[(&str, &OsStr)],
) -> WtResult<Vec<String>> {
    if !crate::git::audit::is_preview() {
        return Ok(vec![]);
    }
    let mut v = vec![];
    for d in drivers(
        cwd,
        args,
        extra_env,
        r"^filter\..*\.(clean|process|smudge)$",
    )? {
        for k in ["clean=", "process=", "smudge=", "required=false"] {
            v.extend(["-c".into(), format!("filter.{d}.{k}")]);
        }
    }
    Ok(v)
}
pub(crate) fn worktree_has_active_clean_filter(root: &Path) -> WtResult<bool> {
    let set = drivers(root, &[], &[], r"^filter\..*\.(clean|process)$")?;
    if set.is_empty() {
        return Ok(false);
    }
    let ls = run_git(
        root,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ],
        &[],
        None,
    )?;
    if !ls.success {
        return Err(invalid_filter());
    }
    if ls.stdout.is_empty() {
        return Ok(false);
    }
    let inputs: Vec<_> = nul_fields(&ls.stdout)?.collect();
    let mut child = build_git_command(root, &["check-attr", "--stdin", "-z", "filter"], &[], &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| WtError::io(root, e))?;
    let mut stdin = child.stdin.take().ok_or_else(invalid_filter)?;
    let out = thread::scope(|scope| {
        let bytes = &ls.stdout;
        let writer = scope.spawn(move || stdin.write_all(bytes));
        let out = child.wait_with_output();
        writer
            .join()
            .map_err(|_| std::io::Error::other("check-attr writer panicked"))??;
        out
    })
    .map_err(|e| WtError::io(root, e))?;
    if !out.status.success() {
        return Err(invalid_filter());
    }
    parse_check_attr_filter_triplets(&inputs, &out.stdout, &set)
}
fn nul_fields(raw: &[u8]) -> WtResult<impl Iterator<Item = &[u8]>> {
    Ok(raw
        .strip_suffix(&[0])
        .ok_or_else(invalid_filter)?
        .split(|b| *b == 0))
}
fn parse_check_attr_filter_triplets(
    inputs: &[&[u8]],
    raw: &[u8],
    drivers: &BTreeSet<String>,
) -> WtResult<bool> {
    let fields: Vec<_> = nul_fields(raw)?.collect();
    if fields.len() != 3 * inputs.len() {
        return Err(invalid_filter());
    }
    let mut active = false;
    for (i, c) in fields.chunks_exact(3).enumerate() {
        if c[0] != inputs[i] || c[1] != b"filter" {
            return Err(invalid_filter());
        }
        let val = std::str::from_utf8(c[2]).map_err(|_| invalid_filter())?;
        active |= drivers.contains(val) || val == "set";
    }
    Ok(active)
}
#[test]
fn malformed_filter_records() {
    for stream in [
        &b"x\0filter\0a"[..],
        b"x\0filter\0",
        b"x\0filter\0a\0y\0filter\0a\0",
        b"y\0filter\0a\0",
        b"x\0other\0a\0",
    ] {
        assert!(parse_check_attr_filter_triplets(&[b"x"], stream, &BTreeSet::new()).is_err());
    }
}

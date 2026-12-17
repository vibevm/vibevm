//! Core Git plumbing, repository discovery, worktree listing, and default-branch cascade.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub mod audit;
mod default_branch;
mod exec;
pub(crate) use exec::worktree_has_active_clean_filter;
pub mod integration;
pub mod remote_exec;

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{WtError, WtResult};
use crate::git::audit::CommandAuditLog;

pub use default_branch::{
    DefaultBranchResult, DefaultBranchSource, LS_REMOTE_TIMEOUT_SECS, WorktreeInfo,
    parse_worktree_porcelain_z,
};
pub use exec::{
    GitCommandOutput, INHERITED_GIT_PATH_VARS, canonicalize_with_parents, run_git,
    run_git_with_timeout, strip_verbatim_prefix, validate_branch_name, worktree_add_args,
};

/// Discovered Git repository context anchored on canonical `git-common-dir`.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::git::RepoContext;
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let ctx = RepoContext::discover(dir.path()).unwrap();
/// assert!(!ctx.is_bare);
/// assert!(!ctx.is_hidden_bare);
/// ```
#[derive(Debug, Clone)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RepoContext {
    pub(crate) lock_scope: crate::lock_guard::ScanScope,
    /// Canonical path to the shared `.git` / bare directory (`--git-common-dir`).
    pub git_common_dir: PathBuf,
    /// Top-level working tree directory when discovered inside a worktree.
    pub worktree_root: Option<PathBuf>,
    /// Logical repository container root (parent of `.git`/`.bare`, or bare dir itself).
    pub repo_root: PathBuf,
    /// Human-friendly repository directory name.
    pub repo_name: String,
    /// Whether `core.bare` is `true` in git config (never uses `--is-bare-repository`).
    pub is_bare: bool,
    /// Whether this is a hidden bare repo (`is_bare && dir_name.starts_with('.')`).
    pub is_hidden_bare: bool,
    /// Always-on audit logger under `<git-common-dir>/vwt/logs/commands.jsonl`.
    pub audit: CommandAuditLog,
}

impl RepoContext {
    /// Discover a repository anchored on canonical `git rev-parse --git-common-dir`.
    ///
    /// Detects bare repositories strictly via `git config --bool core.bare`
    /// (never `--is-bare-repository`) and flags hidden bare repos (`.bare` / `.git`)
    /// when `is_bare && dir_name.starts_with('.')`.
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let bare = dir.path().join(".bare");
    /// assert!(Command::new("git").args(["init", "--bare", "-q"]).arg(&bare).status().unwrap().success());
    /// let ctx = RepoContext::discover(&bare).unwrap();
    /// assert!(ctx.is_bare);
    /// assert!(ctx.is_hidden_bare);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn discover(start_dir: &Path) -> WtResult<Self> {
        let common_out = run_git(start_dir, &["rev-parse", "--git-common-dir"], &[], None)?;
        if !common_out.success {
            return Err(WtError::NotAGitRepo {
                path: start_dir.to_path_buf(),
            });
        }
        let raw_common = PathBuf::from(common_out.stdout_trimmed());
        let joined = if raw_common.is_absolute() {
            raw_common
        } else {
            start_dir.join(raw_common)
        };
        let git_common_dir = canonicalize_with_parents(&joined);
        let audit = CommandAuditLog::new(&git_common_dir);

        let common_str = git_common_dir.to_string_lossy().into_owned();
        let bare_out = run_git(
            &git_common_dir,
            &["--git-dir", &common_str, "config", "--bool", "core.bare"],
            &[],
            Some(&audit),
        )?;
        let is_bare = bare_out.success && bare_out.stdout_trimmed() == "true";
        let dir_name = git_common_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let is_hidden_bare = is_bare && dir_name.starts_with('.');

        let top_out = run_git(
            start_dir,
            &["rev-parse", "--show-toplevel"],
            &[],
            Some(&audit),
        )?;
        let worktree_root = if top_out.success {
            let trimmed = top_out.stdout_trimmed();
            if trimmed.is_empty() {
                None
            } else {
                Some(canonicalize_with_parents(Path::new(&trimmed)))
            }
        } else {
            None
        };

        let repo_root = if is_hidden_bare || dir_name == ".git" {
            git_common_dir
                .parent()
                .map(canonicalize_with_parents)
                .unwrap_or_else(|| git_common_dir.clone())
        } else {
            git_common_dir.clone()
        };

        let raw_name = repo_root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repo".to_owned());
        let repo_name = raw_name
            .strip_suffix(".git")
            .filter(|s| !s.is_empty())
            .unwrap_or(&raw_name)
            .to_owned();

        Ok(Self {
            lock_scope: Default::default(),
            git_common_dir,
            worktree_root,
            repo_root,
            repo_name,
            is_bare,
            is_hidden_bare,
            audit,
        })
    }

    /// Execute a `git` command in `cwd` using this repository's audit log.
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
    /// let ctx = RepoContext::discover(dir.path()).unwrap();
    /// let out = ctx.git(dir.path(), &["status", "--short"]).unwrap();
    /// assert!(out.success);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn git(&self, cwd: &Path, args: &[&str]) -> WtResult<GitCommandOutput> {
        run_git(cwd, args, &[], Some(&self.audit))
    }

    /// Execute a `git` command in `cwd` and return trimmed stdout or [`WtError::Git`].
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
    /// let ctx = RepoContext::discover(dir.path()).unwrap();
    /// let out = ctx.git_checked(dir.path(), &["rev-parse", "--git-common-dir"]).unwrap();
    /// assert!(!out.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn git_checked(&self, cwd: &Path, args: &[&str]) -> WtResult<String> {
        let out = self.git(cwd, args)?;
        if out.success {
            Ok(out.stdout_trimmed())
        } else {
            Err(WtError::Git {
                args: args.join(" "),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                code: out.status_code,
            })
        }
    }

    /// List all non-bare worktrees via `git worktree list --porcelain -z`.
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
    /// let ctx = RepoContext::discover(dir.path()).unwrap();
    /// let wts = ctx.list_worktrees().unwrap();
    /// assert_eq!(wts.len(), 1);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn list_worktrees(&self) -> WtResult<Vec<WorktreeInfo>> {
        let mut out = self.git(
            &self.git_common_dir,
            &["worktree", "list", "--porcelain", "-z"],
        )?;
        if !out.success && out.status_code == Some(129) {
            out = self.git(&self.git_common_dir, &["worktree", "list", "--porcelain"])?;
        }
        if !out.success {
            return Err(WtError::Git {
                args: "worktree list --porcelain".to_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                code: out.status_code,
            });
        }
        Ok(parse_worktree_porcelain_z(&out.stdout)
            .into_iter()
            .filter(|wt| !wt.is_bare)
            .collect())
    }

    /// Resolve the repository's default branch via the 4-tier cascade using the
    /// default 10-second `ls-remote` timeout.
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
    /// let ctx = RepoContext::discover(dir.path()).unwrap();
    /// assert_eq!(ctx.default_branch().unwrap().branch, "main");
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn default_branch(&self) -> WtResult<DefaultBranchResult> {
        self.default_branch_with_timeout(Duration::from_secs(LS_REMOTE_TIMEOUT_SECS))
    }

    /// Resolve using local refs and config only when offline.
    /// ```
    /// let _resolve = vibe_wt::git::RepoContext::default_branch_with_offline;
    /// ```
    pub fn default_branch_with_offline(&self, offline: bool) -> WtResult<DefaultBranchResult> {
        default_branch::resolve_default_branch_cascade(
            self,
            Duration::from_secs(LS_REMOTE_TIMEOUT_SECS),
            offline,
        )
    }

    /// Resolve the default branch with an explicit `ls-remote` timeout.
    ///
    /// ```
    /// use std::process::Command;
    /// use std::time::Duration;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q", "-b", "trunk"]).current_dir(dir.path()).status().unwrap().success());
    /// let ctx = RepoContext::discover(dir.path()).unwrap();
    /// let res = ctx.default_branch_with_timeout(Duration::from_secs(1)).unwrap();
    /// assert_eq!(res.branch, "trunk");
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn default_branch_with_timeout(&self, timeout: Duration) -> WtResult<DefaultBranchResult> {
        default_branch::resolve_default_branch_cascade(self, timeout, false)
    }

    /// Read a committed file at `<git_ref>:<rel_path>` (used for bare-repo `.vwt.toml` fallback).
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
    /// let ctx = RepoContext::discover(dir.path()).unwrap();
    /// assert!(ctx.show_file_at_ref("HEAD", ".vwt.toml").unwrap().is_none());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn show_file_at_ref(&self, git_ref: &str, rel_path: &str) -> WtResult<Option<String>> {
        validate_branch_name(git_ref)?;
        let common_str = self.git_common_dir.to_string_lossy().into_owned();
        let spec = format!("{git_ref}:{rel_path}");
        let out = self.git(
            &self.git_common_dir,
            &["--git-dir", &common_str, "show", "--end-of-options", &spec],
        )?;
        if out.success {
            Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned()))
        } else {
            Ok(None)
        }
    }
}

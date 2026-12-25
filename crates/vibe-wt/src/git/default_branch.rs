//! 4-tier default-branch cascade and `git worktree list --porcelain -z` parser.
#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{WtError, WtResult};
use crate::git::RepoContext;
use crate::git::exec::{canonicalize_with_parents, run_git_with_timeout};

/// Default wall-clock timeout in seconds for `git ls-remote --symref`.
pub const LS_REMOTE_TIMEOUT_SECS: u64 = 10;

/// Metadata for a single Git worktree parsed from `git worktree list --porcelain -z`.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::git::WorktreeInfo;
///
/// let wt = WorktreeInfo {
///     path: PathBuf::from("/repo"),
///     head: Some("deadbeef".to_owned()),
///     branch: Some("main".to_owned()),
///     is_bare: false,
///     is_detached: false,
///     is_locked: false,
///     lock_reason: None,
///     is_prunable: false,
///     prunable_reason: None,
/// };
/// assert_eq!(wt.branch.as_deref(), Some("main"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct WorktreeInfo {
    /// Canonicalized worktree directory path.
    pub path: PathBuf,
    /// Commit OID checked out at `HEAD`, if present.
    pub head: Option<String>,
    /// Short branch name (with `refs/heads/` stripped), if on a branch.
    pub branch: Option<String>,
    /// Whether the entry represents the bare repository itself.
    pub is_bare: bool,
    /// Whether the worktree is in detached HEAD state.
    pub is_detached: bool,
    /// Whether the worktree is locked on disk.
    pub is_locked: bool,
    /// Optional lock reason recorded by git.
    pub lock_reason: Option<String>,
    /// Whether git marks the worktree as prunable.
    pub is_prunable: bool,
    /// Optional prunable reason recorded by git.
    pub prunable_reason: Option<String>,
}

/// Which tier of the 4-tier cascade resolved the repository's default branch.
///
/// ```
/// use vibe_wt::git::DefaultBranchSource;
///
/// assert_ne!(DefaultBranchSource::CachedConfig, DefaultBranchSource::LocalInference);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum DefaultBranchSource {
    /// Resolved from cached `vwt.default-branch` git config.
    CachedConfig,
    /// Resolved from local `refs/remotes/<remote>/HEAD`.
    RemoteHead,
    /// Resolved live from `git ls-remote --symref` (and cached).
    LsRemote,
    /// Inferred from local `init.defaultBranch`, single branch, or conventional names.
    LocalInference,
    /// Fell back to local inference after `ls-remote` timed out (never cached).
    TimeoutFallback,
}

/// Outcome of the 4-tier default branch resolution cascade.
///
/// ```
/// use vibe_wt::git::{DefaultBranchResult, DefaultBranchSource};
///
/// let res = DefaultBranchResult {
///     branch: "main".to_owned(),
///     source: DefaultBranchSource::LocalInference,
/// };
/// assert_eq!(res.branch, "main");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DefaultBranchResult {
    /// Resolved short default branch name.
    pub branch: String,
    /// Cascade tier that produced the result.
    pub source: DefaultBranchSource,
}

/// Parse NUL-delimited `git worktree list --porcelain -z` bytes into [`WorktreeInfo`] records.
///
/// ```
/// use vibe_wt::git::parse_worktree_porcelain_z;
///
/// let raw = b"worktree /repo\0HEAD abcdef\0branch refs/heads/main\0\0";
/// let items = parse_worktree_porcelain_z(raw);
/// assert_eq!(items.len(), 1);
/// assert_eq!(items[0].branch.as_deref(), Some("main"));
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn parse_worktree_porcelain_z(raw: &[u8]) -> Vec<WorktreeInfo> {
    let mut out = Vec::new();
    let mut current: Option<WorktreeInfo> = None;
    let sep = if raw.contains(&0) { b'\0' } else { b'\n' };
    for raw_token in raw.split(|&b| b == sep) {
        let token_bytes = if sep == b'\n' {
            raw_token.strip_suffix(b"\r").unwrap_or(raw_token)
        } else {
            raw_token
        };
        if token_bytes.is_empty() {
            if let Some(wt) = current.take() {
                out.push(wt);
            }
            continue;
        }
        let token = String::from_utf8_lossy(token_bytes);
        if let Some(p) = token.strip_prefix("worktree ") {
            if let Some(wt) = current.take() {
                out.push(wt);
            }
            current = Some(WorktreeInfo {
                path: canonicalize_with_parents(Path::new(p)),
                head: None,
                branch: None,
                is_bare: false,
                is_detached: false,
                is_locked: false,
                lock_reason: None,
                is_prunable: false,
                prunable_reason: None,
            });
        } else if let Some(wt) = current.as_mut() {
            apply_porcelain_field(wt, &token);
        }
    }
    if let Some(wt) = current {
        out.push(wt);
    }
    out
}

fn apply_porcelain_field(wt: &mut WorktreeInfo, token: &str) {
    if let Some(head) = token.strip_prefix("HEAD ") {
        wt.head = Some(head.to_owned());
    } else if let Some(branch) = token.strip_prefix("branch ") {
        wt.branch = branch.strip_prefix("refs/heads/").map(str::to_owned);
        wt.is_detached = wt.branch.is_none();
    } else if token == "bare" {
        wt.is_bare = true;
    } else if token == "detached" {
        wt.is_detached = true;
    } else if token == "locked" {
        wt.is_locked = true;
    } else if let Some(reason) = token.strip_prefix("locked ") {
        wt.is_locked = true;
        wt.lock_reason = Some(reason.to_owned());
    } else if token == "prunable" {
        wt.is_prunable = true;
    } else if let Some(reason) = token.strip_prefix("prunable ") {
        wt.is_prunable = true;
        wt.prunable_reason = Some(reason.to_owned());
    }
}

pub(crate) fn resolve_default_branch_cascade(
    repo: &RepoContext,
    timeout: Duration,
    offline: bool,
) -> WtResult<DefaultBranchResult> {
    let common_str = repo.git_common_dir.to_string_lossy().into_owned();
    if let Some(cached) = git_config_get(repo, &common_str, "vwt.default-branch")? {
        return Ok(DefaultBranchResult {
            branch: cached,
            source: DefaultBranchSource::CachedConfig,
        });
    }

    let remote = preferred_remote(repo, &common_str)?;
    let mut timed_out = false;
    if let Some(remote_name) = remote.as_deref() {
        let symref = format!("refs/remotes/{remote_name}/HEAD");
        let head_out = repo.git(
            &repo.git_common_dir,
            &["--git-dir", &common_str, "symbolic-ref", "--short", &symref],
        )?;
        if head_out.success {
            let raw = head_out.stdout_trimmed();
            let prefix = format!("{remote_name}/");
            let branch = raw.strip_prefix(&prefix).unwrap_or(&raw).to_owned();
            if !branch.is_empty() {
                return Ok(DefaultBranchResult {
                    branch,
                    source: DefaultBranchSource::RemoteHead,
                });
            }
        }

        if offline {
            return Ok(DefaultBranchResult {
                branch: infer_local_default_branch(repo, &common_str)?,
                source: DefaultBranchSource::LocalInference,
            });
        }
        let ls_args = [
            "--git-dir",
            common_str.as_str(),
            "ls-remote",
            "--symref",
            "--",
            remote_name,
            "HEAD",
        ];
        match run_git_with_timeout(
            &repo.git_common_dir,
            &ls_args,
            timeout,
            &[],
            Some(&repo.audit),
        ) {
            Ok(out) if out.success => {
                if let Some(branch) = parse_ls_remote_symref_head(&out.stdout_trimmed()) {
                    let _ = repo.git(
                        &repo.git_common_dir,
                        &[
                            "--git-dir",
                            &common_str,
                            "config",
                            "vwt.default-branch",
                            &branch,
                        ],
                    );
                    return Ok(DefaultBranchResult {
                        branch,
                        source: DefaultBranchSource::LsRemote,
                    });
                }
            }
            Ok(_) => {}
            Err(WtError::GitTimeout { .. }) => {
                // NEVER persist a timeout fallback into `vwt.default-branch`.
                timed_out = true;
            }
            Err(err) => return Err(err),
        }
    }

    let inferred = infer_local_default_branch(repo, &common_str)?;
    Ok(DefaultBranchResult {
        branch: inferred,
        source: if timed_out {
            DefaultBranchSource::TimeoutFallback
        } else {
            DefaultBranchSource::LocalInference
        },
    })
}

fn git_config_get(repo: &RepoContext, common_str: &str, key: &str) -> WtResult<Option<String>> {
    let out = repo.git(
        &repo.git_common_dir,
        &["--git-dir", common_str, "config", "--get", key],
    )?;
    if out.success {
        let val = out.stdout_trimmed();
        if !val.is_empty() {
            return Ok(Some(val));
        }
    }
    Ok(None)
}

fn preferred_remote(repo: &RepoContext, common_str: &str) -> WtResult<Option<String>> {
    let out = repo.git(&repo.git_common_dir, &["--git-dir", common_str, "remote"])?;
    if !out.success {
        return Ok(None);
    }
    let remotes: Vec<String> = out
        .stdout_trimmed()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if remotes.iter().any(|r| r == "origin") {
        return Ok(Some("origin".to_owned()));
    }
    Ok(remotes.into_iter().next())
}

fn infer_local_default_branch(repo: &RepoContext, common_str: &str) -> WtResult<String> {
    let branches_out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            common_str,
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads",
        ],
    )?;
    let branches: Vec<String> = if branches_out.success {
        branches_out
            .stdout_trimmed()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    } else {
        Vec::new()
    };

    if branches.is_empty() {
        let head_sym = repo.git(
            &repo.git_common_dir,
            &["--git-dir", common_str, "symbolic-ref", "--short", "HEAD"],
        )?;
        if head_sym.success {
            let name = head_sym.stdout_trimmed();
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    if let Some(init_def) = git_config_get(repo, common_str, "init.defaultBranch")?
        && (branches.is_empty() || branches.iter().any(|b| b == &init_def))
    {
        return Ok(init_def);
    }
    if branches.len() == 1
        && let Some(only) = branches.first()
    {
        return Ok(only.clone());
    }
    for candidate in ["main", "master", "develop", "trunk"] {
        if branches.iter().any(|b| b == candidate) {
            return Ok(candidate.to_owned());
        }
    }
    let head_sym = repo.git(
        &repo.git_common_dir,
        &["--git-dir", common_str, "symbolic-ref", "--short", "HEAD"],
    )?;
    if head_sym.success {
        let name = head_sym.stdout_trimmed();
        if !name.is_empty() {
            return Ok(name);
        }
    }
    Ok("main".to_owned())
}

fn parse_ls_remote_symref_head(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("ref: refs/heads/")
            && let Some((branch, target)) = rest.split_once('\t')
            && target.trim() == "HEAD"
            && !branch.trim().is_empty()
        {
            return Some(branch.trim().to_owned());
        }
    }
    None
}

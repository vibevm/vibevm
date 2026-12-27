//! 6-tier cost-ordered branch integration ladder with read-only object redirection.
//!
//! Tiers evaluated strictly from cheapest to most expensive:
//! 1. [`IntegrationReason::SameCommit`] — tip OID equals target OID.
//! 2. [`IntegrationReason::Ancestor`] — `git merge-base --is-ancestor`.
//! 3. [`IntegrationReason::NoAddedChanges`] — empty 3-dot diff (`target...branch`).
//! 4. [`IntegrationReason::TreesMatch`] — identical tree OIDs.
//! 5. [`IntegrationReason::MergeAddsNothing`] — `git merge-tree --write-tree`
//!    run with `GIT_OBJECT_DIRECTORY` redirected to a throwaway tempdir and
//!    `GIT_ALTERNATE_OBJECT_DIRECTORIES` pointing to `<git-common-dir>/objects`.
//! 6. [`IntegrationReason::PatchIdMatch`] — `git patch-id --verbatim` comparing
//!    the branch's squashed diff against up to 500 commits on target.

#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::error::{WtError, WtResult};
use crate::git::{INHERITED_GIT_PATH_VARS, RepoContext, run_git, validate_branch_name};

/// Maximum number of commits inspected on the target branch during tier-6
/// [`IntegrationReason::PatchIdMatch`] scanning.
pub const MAX_PATCH_ID_COMMITS: usize = 500;

/// Cost-ordered proof explaining why a branch is already integrated into a target.
///
/// ```
/// use vibe_wt::git::integration::IntegrationReason;
///
/// assert_ne!(IntegrationReason::SameCommit, IntegrationReason::PatchIdMatch);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum IntegrationReason {
    /// Tier 1: branch tip commit OID matches target commit OID.
    SameCommit,
    /// Tier 2: branch tip is an ancestor of target.
    Ancestor,
    /// Tier 3: three-dot diff `target...branch` has zero changes.
    NoAddedChanges,
    /// Tier 4: branch tree OID equals target tree OID.
    TreesMatch,
    /// Tier 5: `git merge-tree --write-tree` produces target's exact tree.
    MergeAddsNothing,
    /// Tier 6: squashed branch patch-id matches a commit on target (capped at 500 commits).
    PatchIdMatch,
}

/// Result of checking whether `branch` is integrated into `target_branch`.
///
/// ```
/// use vibe_wt::git::integration::{IntegrationCheck, IntegrationReason};
///
/// let res = IntegrationCheck {
///     branch: "feat/a".to_owned(),
///     source_oid: None,
///     target_ref: "refs/heads/main".to_owned(),
///     target_oid: "0123456789abcdef".to_owned(),
///     reason: Some(IntegrationReason::SameCommit),
/// };
/// assert!(res.is_integrated());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct IntegrationCheck {
    /// Branch evaluated for integration.
    pub branch: String,
    /// Local branch tip actually evaluated by the integration ladder.
    pub source_oid: Option<String>,
    /// Effective target ref (local or upstream when upstream is ahead).
    pub target_ref: String,
    /// Commit OID of `target_ref`.
    pub target_oid: String,
    /// Integration tier that matched, or `None` if unintegrated work remains.
    pub reason: Option<IntegrationReason>,
}

impl IntegrationCheck {
    /// Checkout cleanup accepts integrated net changes, but never empty or reverted work.
    pub(crate) fn removal_safe(&self) -> bool {
        self.is_integrated() && self.reason != Some(IntegrationReason::NoAddedChanges)
    }
    /// Only ancestry proves that deleting the source loses no commits.
    /// Content-equivalence tiers remain useful for display and checkout cleanup.
    pub const fn commits_reachable(&self) -> bool {
        matches!(
            self.reason,
            Some(IntegrationReason::SameCommit | IntegrationReason::Ancestor)
        )
    }
    /// Return `true` when any of the 6 integration tiers matched.
    ///
    /// ```
    /// use vibe_wt::git::integration::IntegrationCheck;
    ///
    /// let unmerged = IntegrationCheck {
    ///     branch: "wip".to_owned(),
    ///     source_oid: None,
    ///     target_ref: "refs/heads/main".to_owned(),
    ///     target_oid: "abc".to_owned(),
    ///     reason: None,
    /// };
    /// assert!(!unmerged.is_integrated());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn is_integrated(&self) -> bool {
        self.reason.is_some()
    }
}

/// Resolve the effective target `(ref_name, commit_oid)` for `target_branch`,
/// preferring its upstream tracking ref whenever local is behind upstream so
/// remotely merged branches are recognized even before `git pull`.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::git::RepoContext;
/// use vibe_wt::git::integration::resolve_effective_target;
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let ctx = RepoContext::discover(dir.path()).unwrap();
/// let (target_ref, oid) = resolve_effective_target(&ctx, "main").unwrap();
/// assert_eq!(target_ref, "refs/heads/main");
/// assert_eq!(oid.len(), 40);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn resolve_effective_target(
    repo: &RepoContext,
    target_branch: &str,
) -> WtResult<(String, String)> {
    validate_branch_name(target_branch)?;
    let local_ref = format!("refs/heads/{target_branch}");
    let local_oid = resolve_commit_oid(repo, &local_ref)?;

    let upstream_ref = resolve_upstream_ref_name(repo, target_branch)?;
    let upstream_oid = match upstream_ref.as_deref() {
        Some(uref) => resolve_commit_oid(repo, uref)?,
        None => None,
    };

    match (local_oid, upstream_ref, upstream_oid) {
        (Some(l_oid), Some(u_ref), Some(u_oid)) => {
            if l_oid != u_oid && is_ancestor(repo, &l_oid, &u_oid)? {
                Ok((u_ref, u_oid))
            } else {
                Ok((local_ref, l_oid))
            }
        }
        (Some(l_oid), _, _) => Ok((local_ref, l_oid)),
        (None, Some(u_ref), Some(u_oid)) => Ok((u_ref, u_oid)),
        (None, _, _) => {
            let direct = resolve_commit_oid(repo, target_branch)?.ok_or_else(|| WtError::Git {
                args: format!("rev-parse --verify --end-of-options {target_branch}^{{commit}}"),
                stderr: format!("cannot resolve target branch `{target_branch}`"),
                code: Some(128),
            })?;
            Ok((target_branch.to_owned(), direct))
        }
    }
}

/// Evaluate the 6-tier cost-ordered integration ladder for `branch` against `target_branch`.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::git::RepoContext;
/// use vibe_wt::git::integration::{IntegrationReason, check_branch_integration};
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["branch", "feat"]).current_dir(dir.path()).status().unwrap().success());
/// let ctx = RepoContext::discover(dir.path()).unwrap();
/// let check = check_branch_integration(&ctx, "feat", "main").unwrap();
/// assert_eq!(check.reason, Some(IntegrationReason::SameCommit));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn check_branch_integration(
    repo: &RepoContext,
    branch: &str,
    target_branch: &str,
) -> WtResult<IntegrationCheck> {
    validate_branch_name(branch)?;
    let (target_ref, target_oid) = resolve_effective_target(repo, target_branch)?;
    let branch_oid = branch_oid(repo, branch)?;
    let reason = evaluate_ladder(repo, &branch_oid, &target_oid)?;
    Ok(IntegrationCheck {
        branch: branch.to_owned(),
        source_oid: Some(branch_oid),
        target_ref,
        target_oid,
        reason,
    })
}

fn evaluate_ladder(
    repo: &RepoContext,
    branch_oid: &str,
    target_oid: &str,
) -> WtResult<Option<IntegrationReason>> {
    // Tier 1: SameCommit
    if branch_oid == target_oid {
        return Ok(Some(IntegrationReason::SameCommit));
    }
    // Tier 2: Ancestor
    if is_ancestor(repo, branch_oid, target_oid)? {
        return Ok(Some(IntegrationReason::Ancestor));
    }
    // Tier 3: NoAddedChanges (empty three-dot diff target...branch)
    if no_added_changes(repo, target_oid, branch_oid)? {
        return Ok(Some(IntegrationReason::NoAddedChanges));
    }
    // Tier 4: TreesMatch
    let branch_tree = resolve_tree_oid(repo, branch_oid)?;
    let target_tree = resolve_tree_oid(repo, target_oid)?;
    if branch_tree == target_tree {
        return Ok(Some(IntegrationReason::TreesMatch));
    }
    // Tier 5: MergeAddsNothing (read-only object redirection via GIT_OBJECT_DIRECTORY)
    if merge_adds_nothing_readonly(repo, target_oid, branch_oid, &target_tree)? {
        return Ok(Some(IntegrationReason::MergeAddsNothing));
    }
    // Tier 6: PatchIdMatch (capped at MAX_PATCH_ID_COMMITS = 500)
    if patch_id_matches_target(repo, target_oid, branch_oid)? {
        return Ok(Some(IntegrationReason::PatchIdMatch));
    }
    Ok(None)
}

/// Resolve the exact local branch tip without consulting other ref namespaces.
/// ```no_run
/// # use vibe_wt::{branch_oid, RepoContext};
/// # let repo = RepoContext::discover(std::path::Path::new("."))?;
/// let tip = branch_oid(&repo, "main")?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn branch_oid(repo: &RepoContext, branch: &str) -> WtResult<String> {
    repo.git_checked(
        &repo.git_common_dir,
        &["rev-parse", "--verify", &local_ref(branch)?],
    )
}

fn local_ref(branch: &str) -> WtResult<String> {
    if !crate::is_valid_literal_branch_name(branch) {
        return Err(WtError::InvalidBranchName {
            name: branch.into(),
            reason: "expected a literal local branch name".into(),
        });
    }
    Ok(format!("refs/heads/{branch}"))
}

/// Check ancestry against an immutable launch tip without staging any changes.
/// ```no_run
/// # use vibe_wt::{branch_oid, is_branch_integrated_into_oid, RepoContext};
/// # let repo = RepoContext::discover(std::path::Path::new("."))?;
/// let launch = branch_oid(&repo, "main")?;
/// let merged = is_branch_integrated_into_oid(&repo, "topic", &launch)?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn is_branch_integrated_into_oid(
    repo: &RepoContext,
    branch: &str,
    target_oid: &str,
) -> WtResult<bool> {
    if !matches!(target_oid.len(), 40 | 64) || !target_oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(WtError::InvalidInput {
            field: "target_oid".into(),
            reason: "expected a full commit object ID".into(),
        });
    }
    let source = local_ref(branch)?;
    let args = ["merge-base", "--is-ancestor", &source, target_oid];
    let out = repo.git(&repo.git_common_dir, &args)?;
    match out.status_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        code => Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).trim().into(),
            code,
        }),
    }
}

/// Check whether a local branch is reachable from another local branch's current tip.
/// ```no_run
/// # use vibe_wt::{is_branch_integrated_into, RepoContext};
/// # let repo = RepoContext::discover(std::path::Path::new("."))?;
/// let merged = is_branch_integrated_into(&repo, "topic", "main")?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn is_branch_integrated_into(
    repo: &RepoContext,
    branch: &str,
    target_branch: &str,
) -> WtResult<bool> {
    is_branch_integrated_into_oid(repo, branch, &branch_oid(repo, target_branch)?)
}

fn common_git_dir_arg(repo: &RepoContext) -> String {
    repo.git_common_dir.to_string_lossy().into_owned()
}

fn resolve_commit_oid(repo: &RepoContext, git_ref: &str) -> WtResult<Option<String>> {
    let common = common_git_dir_arg(repo);
    let spec = format!("{git_ref}^{{commit}}");
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "rev-parse",
            "--verify",
            "--end-of-options",
            &spec,
        ],
    )?;
    if out.success {
        let oid = out.stdout_trimmed();
        if !oid.is_empty() {
            return Ok(Some(oid));
        }
    }
    Ok(None)
}

fn resolve_tree_oid(repo: &RepoContext, commit_oid: &str) -> WtResult<String> {
    let common = common_git_dir_arg(repo);
    let spec = format!("{commit_oid}^{{tree}}");
    repo.git_checked(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "rev-parse",
            "--verify",
            "--end-of-options",
            &spec,
        ],
    )
}

fn resolve_upstream_ref_name(repo: &RepoContext, target_branch: &str) -> WtResult<Option<String>> {
    let common = common_git_dir_arg(repo);
    let upstream_spec = format!("{target_branch}@{{upstream}}");
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "rev-parse",
            "--verify",
            "--symbolic-full-name",
            "--end-of-options",
            &upstream_spec,
        ],
    )?;
    if out.success {
        let name = out.stdout_trimmed();
        if !name.is_empty() {
            return Ok(Some(name));
        }
    }
    let fallback = format!("refs/remotes/origin/{target_branch}");
    if resolve_commit_oid(repo, &fallback)?.is_some() {
        return Ok(Some(fallback));
    }
    Ok(None)
}

fn is_ancestor(repo: &RepoContext, ancestor_oid: &str, descendant_oid: &str) -> WtResult<bool> {
    let common = common_git_dir_arg(repo);
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "merge-base",
            "--is-ancestor",
            ancestor_oid,
            descendant_oid,
        ],
    )?;
    Ok(out.success)
}

fn no_added_changes(repo: &RepoContext, target_oid: &str, branch_oid: &str) -> WtResult<bool> {
    let common = common_git_dir_arg(repo);
    let range = format!("{target_oid}...{branch_oid}");
    let out = repo.git(
        &repo.git_common_dir,
        &["--git-dir", &common, "diff", "--quiet", &range],
    )?;
    Ok(out.success)
}

fn merge_adds_nothing_readonly(
    repo: &RepoContext,
    target_oid: &str,
    branch_oid: &str,
    target_tree_oid: &str,
) -> WtResult<bool> {
    let tmp_objects = tempfile::tempdir().map_err(|err| WtError::io(&repo.git_common_dir, err))?;
    let real_objects = repo.git_common_dir.join("objects");
    let common = common_git_dir_arg(repo);

    let extra_env: [(&str, &OsStr); 2] = [
        ("GIT_OBJECT_DIRECTORY", tmp_objects.path().as_os_str()),
        ("GIT_ALTERNATE_OBJECT_DIRECTORIES", real_objects.as_os_str()),
    ];
    let out = run_git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "merge-tree",
            "--write-tree",
            target_oid,
            branch_oid,
        ],
        &extra_env,
        Some(&repo.audit),
    )?;
    if !out.success {
        return Ok(false);
    }
    let merged_tree = out
        .stdout_trimmed()
        .lines()
        .next()
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    Ok(!merged_tree.is_empty() && merged_tree == target_tree_oid)
}

fn patch_id_matches_target(
    repo: &RepoContext,
    target_oid: &str,
    branch_oid: &str,
) -> WtResult<bool> {
    let common = common_git_dir_arg(repo);
    let mb_out = repo.git(
        &repo.git_common_dir,
        &["--git-dir", &common, "merge-base", target_oid, branch_oid],
    )?;
    if !mb_out.success {
        return Ok(false);
    }
    let merge_base = mb_out.stdout_trimmed();
    if merge_base.is_empty() {
        return Ok(false);
    }

    let branch_diff = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "diff",
            "--no-renames",
            &merge_base,
            branch_oid,
        ],
    )?;
    if !branch_diff.success || branch_diff.stdout.is_empty() {
        return Ok(false);
    }
    let Some(branch_patch_id) = compute_single_patch_id(&repo.git_common_dir, &branch_diff.stdout)?
    else {
        return Ok(false);
    };

    let range = format!("{merge_base}..{target_oid}");
    let limit = MAX_PATCH_ID_COMMITS.to_string();
    let target_stream = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "log",
            "--no-merges",
            "--no-renames",
            "-p",
            "--format=commit %H",
            "-n",
            &limit,
            &range,
        ],
    )?;
    if !target_stream.success || target_stream.stdout.is_empty() {
        return Ok(false);
    }

    let target_patch_ids = compute_stream_patch_ids(&repo.git_common_dir, &target_stream.stdout)?;
    Ok(target_patch_ids.iter().any(|pid| pid == &branch_patch_id))
}

fn compute_single_patch_id(cwd: &Path, diff_bytes: &[u8]) -> WtResult<Option<String>> {
    let ids = compute_stream_patch_ids(cwd, diff_bytes)?;
    Ok(ids.into_iter().next())
}

fn compute_stream_patch_ids(cwd: &Path, diff_bytes: &[u8]) -> WtResult<Vec<String>> {
    let mut cmd = Command::new("git");
    cmd.current_dir(cwd);
    for var in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    cmd.args(["patch-id", "--verbatim"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| WtError::io(cwd, err))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(diff_bytes);
    }
    let output = child
        .wait_with_output()
        .map_err(|err| WtError::io(cwd, err))?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let ids = text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|id| !id.is_empty() && !id.chars().all(|c| c == '0'))
        .map(ToOwned::to_owned)
        .collect();
    Ok(ids)
}

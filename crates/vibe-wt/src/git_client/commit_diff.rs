specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::git::audit::without_preview_writes;
use std::collections::BTreeSet;

/// One rename-aware file change.
/// ```
/// let _: Option<vibe_wt::git_client::CommitDiffFile> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDiffFile {
    /// Git name-status token, including similarity score.
    pub status: String,
    /// Destination path.
    pub path: String,
    /// Source of a rename or copy.
    pub old_path: Option<String>,
    /// Unified patch.
    pub patch: String,
}
/// File changes between two revisions or against the working tree.
/// ```
/// let _: Option<vibe_wt::git_client::CommitDiffReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDiffReport {
    /// Source revision.
    pub left_label: String,
    /// Destination revision or worktree.
    pub right_label: String,
    /// Changes in Git order.
    pub files: Vec<CommitDiffFile>,
}
/// Compare two commits without refreshing the index.
/// ```
/// let _ = vibe_wt::git_client::diff_two_commits;
/// ```
pub fn diff_two_commits(
    worktree_root: &Path,
    left_oid: &str,
    right_oid: &str,
) -> WtResult<CommitDiffReport> {
    diff(worktree_root, left_oid, Some(right_oid))
}
/// Compare a commit to the current tracked working files.
/// ```
/// let _ = vibe_wt::git_client::diff_commit_vs_worktree;
/// ```
pub fn diff_commit_vs_worktree(worktree_root: &Path, oid: &str) -> WtResult<CommitDiffReport> {
    diff(worktree_root, oid, None)
}
pub(super) fn commit_oid(r: &RepoContext, p: &Path, s: &str) -> WtResult<String> {
    commit_op::text(git(
        r,
        p,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{s}^{{commit}}"),
        ],
    )?)
}
fn diff(path: &Path, left: &str, right: Option<&str>) -> WtResult<CommitDiffReport> {
    without_preview_writes(|| {
        let r = RepoContext::discover(path)?;
        let p = &root(&r)?;
        let a = commit_oid(&r, p, left)?;
        let b = right.map(|s| commit_oid(&r, p, s)).transpose()?;
        let mut args = vec![
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-M",
            &a,
        ];
        args.extend(b.as_deref());
        let mut names = args.clone();
        names.extend(["--name-status", "-z", "--"]);
        let raw = String::from_utf8(git(&r, p, &names)?).map_err(invalid)?;
        let mut fields = raw.split_terminator('\0');
        let mut files = vec![];
        while let Some(status) = fields.next() {
            let mut next = || fields.next().ok_or_else(|| invalid("missing diff path"));
            let old_path = status.starts_with(['R', 'C']).then(&mut next).transpose()?;
            let path = next()?;
            let mut patch = args.clone();
            patch.extend(["-p", "--", path]);
            patch.extend(old_path);
            files.push(CommitDiffFile {
                status: status.into(),
                path: path.into(),
                old_path: old_path.map(String::from),
                patch: String::from_utf8_lossy(&git(&r, p, &patch)?).into_owned(),
            });
        }
        Ok(CommitDiffReport {
            left_label: left.into(),
            right_label: right.unwrap_or("Worktree").into(),
            files,
        })
    })
}

// Include unchanged target paths: a staged deletion may have left untracked bytes there.
pub(crate) fn check_obstructions(r: &RepoContext, p: &Path, target: &str) -> WtResult<()> {
    let raw = git(
        r,
        p,
        &[
            "status",
            "--porcelain",
            "--no-renames",
            "--ignored",
            "-uall",
            "-z",
        ],
    )?;
    let mut others = BTreeSet::new();
    for row in raw.split(|b| *b == 0) {
        if row.starts_with(b"?? ") || row.starts_with(b"!! ") {
            others.insert(
                std::str::from_utf8(&row[3..])
                    .map_err(invalid)?
                    .trim_end_matches('/'),
            );
        }
    }
    if others.is_empty() {
        return Ok(());
    }
    let mut files = git(
        r,
        p,
        &[
            "diff-tree",
            "--no-commit-id",
            "--no-renames",
            "--diff-filter=AMT",
            "-r",
            "--name-only",
            "-z",
            "HEAD",
            target,
        ],
    )?;
    files.extend(git(r, p, &["ls-tree", "-r", "--name-only", "-z", target])?);
    for f in files.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let path = std::str::from_utf8(f).map_err(invalid)?;
        let prefix = format!("{path}/");
        if others
            .range(prefix.as_str()..)
            .next()
            .is_some_and(|s| s.starts_with(&prefix))
            || Path::new(path)
                .ancestors()
                .any(|a| others.contains(a.to_str().unwrap_or_default()))
        {
            return Err(invalid(format!("untracked or ignored obstruction: {path}")));
        }
    }
    Ok(())
}
pub(super) fn reset_evidence(
    r: &RepoContext,
    p: &Path,
    report: &mut HistoryOpReport,
) -> WtResult<()> {
    let dropped = git(
        r,
        p,
        &[
            "rev-list",
            &format!("{}..{}", report.after_oid, report.before_oid),
        ],
    )?;
    if dropped.is_empty() {
        return Ok(());
    }
    let doc = crate::family::FamilyStore::new(&r.git_common_dir).read()?;
    let upstream = optional_git(r, p, &["rev-parse", "--symbolic-full-name", "@{upstream}"])?;
    let mut refs = BTreeSet::new();
    let mut children = BTreeSet::new();
    for oid in std::str::from_utf8(&dropped).map_err(invalid)?.lines() {
        let raw = git(
            r,
            p,
            &[
                "for-each-ref",
                "--contains",
                oid,
                "--format=%(refname)",
                "refs/remotes",
            ],
        )?;
        refs.extend(
            std::str::from_utf8(&raw)
                .map_err(invalid)?
                .lines()
                .map(String::from),
        );
        for b in doc.branches.values() {
            if (report.branch.is_some() && b.logical_parent == report.branch)
                || b.fork_frontier.iter().any(|f| f == oid)
            {
                children.insert(b.full_ref.clone());
            }
            if let Some(obs) = &b.remote_cache
                && let Some(remote) = &obs.remote_oid
            {
                if remote == oid
                    || (remote.bytes().all(|v| v.is_ascii_hexdigit())
                        && r.git(
                            p,
                            &[
                                "--no-optional-locks",
                                "merge-base",
                                "--is-ancestor",
                                oid,
                                remote,
                            ],
                        )?
                        .success)
                {
                    refs.insert(
                        obs.tracking_ref
                            .clone()
                            .unwrap_or_else(|| format!("cached:{}", b.full_ref)),
                    );
                }
            }
        }
    }
    report.pushed_refs = refs.into_iter().collect();
    report
        .pushed_refs
        .sort_by_key(|s| Some(s) != upstream.as_ref());
    report.aligned_children = children.into_iter().collect();
    Ok(())
}

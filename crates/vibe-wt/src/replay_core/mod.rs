//! Object replay shared by subtree and interactive operations.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
/// Durable interactive operations.
/// ```
/// use vibe_wt::replay_core::rebase_interactive::RebaseAction;
/// ```
pub mod rebase_interactive;
mod session_store;
/// Single-operation linear replay plans.
/// ```
/// use vibe_wt::replay_core::shortcuts::drop_commits;
/// ```
pub mod shortcuts;
use crate::{
    RepoContext, WtError, WtResult, family::*, git::audit::without_preview_writes, run_git,
};
pub use rebase_interactive::*;
use serde::{Deserialize, Serialize};
pub use shortcuts::*;
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::{Path, PathBuf},
};

fn bad(reason: impl ToString) -> WtError {
    WtError::MergePrecondition {
        reason: reason.to_string(),
    }
}
fn require(ok: bool, reason: &str) -> WtResult<()> {
    if ok { Ok(()) } else { Err(bad(reason)) }
}
fn checked(out: crate::GitCommandOutput) -> WtResult<String> {
    if !out.success {
        return Err(bad(String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8(out.stdout)
        .map_err(bad)?
        .trim_end_matches('\n')
        .into())
}
fn git(p: &Path, args: &[&str]) -> WtResult<String> {
    checked(run_git(
        p,
        args,
        &[("GIT_OPTIONAL_LOCKS", OsStr::new("0"))],
        None,
    )?)
}
fn oid(p: &Path, name: &str) -> WtResult<String> {
    let value = git(
        p,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{name}^{{commit}}"),
        ],
    )?;
    require(
        value.len() == 40 && is_valid_hex_oid(&value),
        "expected SHA-1 commit",
    )?;
    Ok(value)
}
fn branch(p: &Path) -> WtResult<Option<String>> {
    let out = run_git(p, &["symbolic-ref", "-q", "HEAD"], &[], None)?;
    if out.status_code == Some(1) {
        return Ok(None);
    }
    Ok(Some(
        checked(out)?
            .strip_prefix("refs/heads/")
            .ok_or_else(|| bad("non-local HEAD"))?
            .into(),
    ))
}
/// Original commit identity and message.
/// ```
/// use vibe_wt::replay_core::CommitMeta;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitMeta {
    pub subject: String,
    pub message: String,
    pub author_name: String,
    pub author_email: String,
    pub author_date: String,
    pub parents: Vec<String>,
}
/// Inspect a commit without refreshing the checkout.
/// ```
/// let _read = vibe_wt::replay_core::read_commit_meta;
/// ```
pub fn read_commit_meta(repo: &RepoContext, id: &str) -> WtResult<CommitMeta> {
    without_preview_writes(|| {
        let raw = git(
            &repo.git_common_dir,
            &[
                "--no-optional-locks",
                "show",
                "-s",
                "--no-show-signature",
                "--format=%s%x00%B%x00%an%x00%ae%x00%aI%x00%P",
                "--end-of-options",
                id,
                "--",
            ],
        )?;
        let fields = raw.split('\0').collect::<Vec<_>>();
        let [s, m, n, e, d, p] = fields.as_slice() else {
            return Err(bad("missing commit metadata"));
        };
        Ok(CommitMeta {
            subject: s.to_string(),
            message: m.strip_suffix('\n').unwrap_or(m).into(),
            author_name: n.to_string(),
            author_email: e.to_string(),
            author_date: d.to_string(),
            parents: p.split_whitespace().map(String::from).collect(),
        })
    })
}
/// Conflict means no commit was made and the checkout was not touched.
/// ```
/// use vibe_wt::replay_core::ReplayStepResult::Conflict;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayStepResult {
    Committed { new_oid: String, tree_oid: String },
    Conflict,
}
/// Create the synthetic parent of a root patch.
/// ```
/// use vibe_wt::replay_core::ReplayStepResult;
/// ```
pub(crate) fn empty_base_commit(repo: &RepoContext) -> WtResult<String> {
    let c = &repo.git_common_dir;
    git(
        c,
        &[
            "commit-tree",
            &git(c, &["mktree"])?,
            "-m",
            "Empty replay base",
        ],
    )
}
fn commit(
    repo: &RepoContext,
    tree: &str,
    parents: &[String],
    message: &str,
    name: &str,
    email: &str,
    date: &str,
) -> WtResult<String> {
    let mut args = vec!["-c", "commit.gpgSign=false", "commit-tree", tree];
    for p in parents {
        args.extend(["-p", p]);
    }
    args.extend(["-m", message]);
    checked(run_git(
        &repo.repo_root,
        &args,
        &[
            ("GIT_AUTHOR_NAME", OsStr::new(name)),
            ("GIT_AUTHOR_EMAIL", OsStr::new(email)),
            ("GIT_AUTHOR_DATE", OsStr::new(date)),
        ],
        None,
    )?)
}
fn replay(
    repo: &RepoContext,
    base: &str,
    source: &str,
    message: Option<&str>,
    fold: bool,
) -> WtResult<ReplayStepResult> {
    let src = read_commit_meta(repo, source)?;
    let parent = match src.parents.first() {
        Some(p) => p.clone(),
        None => empty_base_commit(repo)?,
    };
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "merge-tree",
            "--write-tree",
            &format!("--merge-base={parent}"),
            base,
            source,
        ],
    )?;
    if out.status_code == Some(1) {
        return Ok(ReplayStepResult::Conflict);
    }
    let tree = checked(out)?
        .lines()
        .next()
        .ok_or_else(|| bad("merge-tree omitted tree"))?
        .to_owned();
    let author = if fold {
        read_commit_meta(repo, base)?
    } else {
        src
    };
    let parents = if fold {
        author.parents.clone()
    } else {
        vec![base.into()]
    };
    let new_oid = commit(
        repo,
        &tree,
        &parents,
        message.unwrap_or(&author.message),
        &author.author_name,
        &author.author_email,
        &author.author_date,
    )?;
    Ok(ReplayStepResult::Committed {
        new_oid,
        tree_oid: tree,
    })
}
/// Replay a first-parent delta without moving any ref.
/// ```
/// let _pick = vibe_wt::replay_core::replay_commit_object_only;
/// ```
pub fn replay_commit_object_only(
    repo: &RepoContext,
    base_oid: &str,
    source_oid: &str,
    message_override: Option<&str>,
) -> WtResult<ReplayStepResult> {
    replay(repo, base_oid, source_oid, message_override, false)
}
/// Amend a base object, retaining its author and complete parent list.
/// ```
/// let _fold = vibe_wt::replay_core::fold_commit_into_base_object_only;
/// ```
pub fn fold_commit_into_base_object_only(
    repo: &RepoContext,
    base_oid: &str,
    source_oid: &str,
    combined_message: &str,
) -> WtResult<ReplayStepResult> {
    replay(repo, base_oid, source_oid, Some(combined_message), true)
}
/// Checkout blocking a rewrite.
/// ```
/// use vibe_wt::replay_core::SiblingConflict;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiblingConflict {
    pub branch: String,
    pub worktree_path: PathBuf,
    pub place_badge: Option<String>,
    pub reason: String,
}
/// Child whose fork may need alignment.
/// ```
/// use vibe_wt::replay_core::AffectedChildBranch;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectedChildBranch {
    pub branch: String,
    pub place_badge: Option<String>,
    pub worktree_path: Option<PathBuf>,
}
/// Full rewrite frontier, including dropped commits.
/// ```
/// use vibe_wt::replay_core::RewriteSafetyReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewriteSafetyReport {
    pub current_branch: Option<String>,
    pub head_oid: String,
    pub affected_oids: Vec<String>,
    pub sibling_conflict: Option<SiblingConflict>,
    pub child_branches: Vec<AffectedChildBranch>,
    pub pushed_refs: Vec<String>,
    pub needs_force_push: bool,
}
/// Inspect worktree, family and published ancestry without mutation.
/// ```
/// let _inspect = vibe_wt::replay_core::inspect_rewrite_safety;
/// ```
pub fn inspect_rewrite_safety(
    repo: &RepoContext,
    worktree_root: &Path,
    onto_oid: &str,
) -> WtResult<RewriteSafetyReport> {
    without_preview_writes(|| {
        inspect_branch_rewrite_safety(repo, worktree_root, None, None, onto_oid, None, false)
    })
}
fn affected(b: &BranchRecord, parent: &str, ids: &[String]) -> bool {
    b.full_ref != parent
        && (b.logical_parent.as_deref() == Some(parent)
            || b.fork_frontier.iter().any(|id| ids.contains(id)))
}
fn inspect_branch_rewrite_safety(
    repo: &RepoContext,
    p: &Path,
    explicit_branch: Option<&str>,
    head_oid_override: Option<&str>,
    onto: &str,
    explicit_affected: Option<&[String]>,
    skip_self_lease_probe: bool,
) -> WtResult<RewriteSafetyReport> {
    let c = &repo.git_common_dir;
    let current_branch = explicit_branch.map(String::from).or(branch(p)?);
    let head_oid = match head_oid_override {
        Some(h) => h.into(),
        None => oid(p, "HEAD")?,
    };
    let affected_oids = match explicit_affected {
        Some(ids) => ids.to_vec(),
        None => git(
            p,
            &[
                "--no-optional-locks",
                "rev-list",
                &format!("{}..{head_oid}", oid(p, onto)?),
            ],
        )?
        .lines()
        .map(String::from)
        .collect(),
    };
    let doc = FamilyStore::new(c).read()?;
    let short = current_branch.as_deref().unwrap_or_default();
    let full = local_branch_ref(short);
    let worktrees = repo.list_worktrees()?;
    let badge = |path: &Path| {
        doc.places
            .values()
            .find(|x| Path::new(&x.path) == path)
            .map(|x| x.display_coordinate())
    };
    let mut sibling_conflict = None;
    for w in &worktrees {
        if w.is_prunable {
            continue;
        }
        let here = crate::canonicalize_with_parents(&w.path) == crate::canonicalize_with_parents(p);
        let reason = if !here && w.branch.as_deref() == Some(short) {
            "branch attached in another checkout".into()
        } else if here
            && !skip_self_lease_probe
            && let Err(e) = crate::lease::ensure_unleased_strict_readonly(c, p, "rewrite")
        {
            e.to_string()
        } else {
            continue;
        };
        sibling_conflict = Some(SiblingConflict {
            branch: short.into(),
            worktree_path: w.path.clone(),
            place_badge: badge(&w.path),
            reason,
        });
        break;
    }
    let child_branches = doc
        .branches
        .values()
        .filter(|b| affected(b, &full, &affected_oids))
        .map(|b| {
            let path = worktrees
                .iter()
                .find(|w| w.branch.as_deref() == Some(&b.name))
                .map(|w| w.path.clone());
            AffectedChildBranch {
                branch: b.name.clone(),
                place_badge: path.as_deref().and_then(badge),
                worktree_path: path,
            }
        })
        .collect();
    let upstream = git(p, &["for-each-ref", "--format=%(upstream)", &full])?;
    let mut refs = BTreeSet::new();
    for id in &affected_oids {
        if !upstream.is_empty()
            && repo
                .git(p, &["merge-base", "--is-ancestor", id, &upstream])?
                .success
        {
            refs.insert(upstream.clone());
        }
        refs.extend(
            git(
                p,
                &[
                    "for-each-ref",
                    "--contains",
                    id,
                    "--format=%(refname)",
                    "refs/remotes",
                ],
            )?
            .lines()
            .map(String::from),
        );
        for b in doc.branches.values() {
            if let Some(cache) = &b.remote_cache
                && let Some(remote) = &cache.remote_oid
            {
                let out = repo.git(p, &["merge-base", "--is-ancestor", id, remote])?;
                if remote == id || out.success {
                    refs.insert(
                        cache
                            .tracking_ref
                            .clone()
                            .unwrap_or_else(|| b.full_ref.clone()),
                    );
                }
            }
        }
    }
    let mut pushed_refs: Vec<_> = refs.into_iter().collect();
    pushed_refs.sort_by_key(|r| r != &upstream);
    Ok(RewriteSafetyReport {
        current_branch,
        head_oid,
        affected_oids,
        sibling_conflict,
        child_branches,
        needs_force_push: !pushed_refs.is_empty(),
        pushed_refs,
    })
}
/// Invalidate obsolete family fork evidence without changing child checkouts.
/// ```
/// use vibe_wt::family::ForkConfidence::Rewritten;
/// ```
pub(crate) fn mark_child_branches_needs_alignment(
    common: &Path,
    parent_full_ref: &str,
    affected_oids: &[String],
) -> WtResult<Vec<String>> {
    Ok(FamilyStore::new(common)
        .change(|d| {
            let mut names = vec![];
            for b in d
                .branches
                .values_mut()
                .filter(|b| affected(b, parent_full_ref, affected_oids))
            {
                b.fork_confidence = ForkConfidence::Rewritten;
                names.push(b.name.clone());
            }
            Ok(names)
        })?
        .0)
}

// Include ignored paths: checkout and reset may otherwise silently overwrite them.
fn unobstructed(p: &Path, target: &str) -> WtResult<()> {
    let others = git(p, &["ls-files", "--others", "-z"])?;
    if others.is_empty() {
        return Ok(());
    }
    let files = git(p, &["ls-tree", "-rz", "--name-only", target])?;
    let paths: BTreeSet<_> = files
        .split_terminator(char::from(0))
        .map(Path::new)
        .collect();
    for name in others.split_terminator(char::from(0)).map(Path::new) {
        require(
            !name.ancestors().any(|a| paths.contains(a))
                && !paths
                    .range(name..)
                    .next()
                    .is_some_and(|x| x.starts_with(name)),
            "untracked or ignored obstruction",
        )?;
    }
    Ok(())
}
fn verify_untracked(p: &Path, e: &crate::shelf::ShelfLayerEntry) -> WtResult<()> {
    use crate::shelf::ShelfEntryKind::*;
    use sha2::{Digest, Sha256};
    let path = p.join(&e.path);
    let parent = path.parent().ok_or_else(|| bad("invalid untracked path"))?;
    require(
        parent.starts_with(p) && crate::canonicalize_with_parents(parent) == parent,
        "untracked path escaped checkout",
    )?;
    let ok = match &e.entry {
        RegularFile { sha256, .. } if !path.is_symlink() => {
            let bytes = std::fs::read(&path).map_err(|e| WtError::io(&path, e))?;
            format!("{:x}", Sha256::digest(bytes)) == *sha256
        }
        Symlink { target, .. } => {
            std::fs::read_link(&path).map_err(|e| WtError::io(&path, e))? == Path::new(target)
        }
        _ => false,
    };
    require(ok, "untracked path changed after capture")
}

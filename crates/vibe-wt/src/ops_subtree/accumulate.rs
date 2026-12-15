specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{ExternalMergeEdge, SubtreeSelection};
use crate::family::{ForkConfidence, is_valid_hex_oid, local_branch_ref};
use crate::git::audit::without_preview_writes;
use crate::ops_merge::{is_ancestor, resolve_ref_commit};
use crate::{RepoContext, WtError, WtResult};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;

/// A cut-off entry, either reused or accumulated with bridge parents.
/// ```
/// use vibe_wt::ops_subtree::AccumulateEntryCommit;
/// fn reused(e: &AccumulateEntryCommit) -> bool { e.reused_identity }
/// ```
#[derive(Debug, Clone)]
pub struct AccumulateEntryCommit {
    pub original_entry_oid: String,
    pub accumulated_oid: String,
    pub parent_oids: Vec<String>,
    pub reused_identity: bool,
}
/// A proposed tip change; this planner never updates refs.
/// ```
/// use vibe_wt::ops_subtree::RewrittenBranchTip;
/// fn name(t: &RewrittenBranchTip) -> &str { &t.full_ref }
/// ```
#[derive(Debug, Clone)]
pub struct RewrittenBranchTip {
    pub full_ref: String,
    pub name: String,
    pub old_tip_oid: String,
    pub new_tip_oid: String,
}
/// Validated rewrite objects, or explicitly non-executable dry-run placeholders.
/// ```
/// use vibe_wt::ops_subtree::AccumulatePlan;
/// fn count(p: &AccumulatePlan) -> usize { p.rewritten_tips.len() }
/// ```
#[derive(Debug, Clone)]
pub struct AccumulatePlan {
    pub destination_oid: String,
    pub entries: Vec<AccumulateEntryCommit>,
    pub rewritten_commits: BTreeMap<String, String>,
    pub rewritten_tips: Vec<RewrittenBranchTip>,
    pub external_merges: Vec<ExternalMergeEdge>,
}
pub(super) fn precondition(reason: impl Into<String>) -> WtError {
    WtError::MergePrecondition {
        reason: reason.into(),
    }
}
pub(super) fn branch_ref(name: &str) -> String {
    local_branch_ref(name.strip_prefix("refs/heads/").unwrap_or(name))
}
pub(super) fn live(repo: &RepoContext, name: &str) -> WtResult<String> {
    resolve_ref_commit(repo, &branch_ref(name))?
        .ok_or_else(|| precondition(format!("missing branch {name}")))
}
pub(super) fn git(repo: &RepoContext, args: &[&str]) -> WtResult<String> {
    repo.git_checked(&repo.git_common_dir, args)
}
fn parents(repo: &RepoContext, oid: &str) -> WtResult<Vec<String>> {
    Ok(git(repo, &["show", "-s", "--format=%P", oid])?
        .split_whitespace()
        .map(str::to_owned)
        .collect())
}
fn topo(repo: &RepoContext, set: &BTreeSet<String>) -> WtResult<Vec<String>> {
    if set.is_empty() {
        return Ok(vec![]);
    }
    let mut args = vec!["rev-list", "--topo-order", "--reverse"];
    args.extend(set.iter().map(String::as_str));
    Ok(git(repo, &args)?
        .lines()
        .filter(|s| set.contains(*s))
        .map(str::to_owned)
        .collect())
}
pub(super) struct OwnedGraph {
    pub commits: Vec<String>,
    entries: Vec<String>,
    pub external: Vec<ExternalMergeEdge>,
}
pub(super) fn owned_graph(
    repo: &RepoContext,
    selection: &SubtreeSelection,
    dst: &str,
) -> WtResult<OwnedGraph> {
    let mut owned = BTreeSet::new();
    let mut seeds = BTreeSet::new();
    let refs: BTreeSet<_> = selection
        .branches
        .iter()
        .map(|b| b.full_ref.as_str())
        .collect();
    let mut cut_off = vec![dst.to_owned()];
    for r in &selection.cut_off_ancestor_refs {
        cut_off.push(live(repo, r)?);
    }
    let mut roots = vec![];
    for b in &selection.branches {
        let defect = |s: &str| precondition(format!("{}: provenance {s}", b.full_ref));
        if !is_valid_hex_oid(&b.tip_oid) || resolve_ref_commit(repo, &b.tip_oid)?.is_none() {
            return Err(defect("tip is not an existing commit"));
        }
        if live(repo, &b.full_ref)? != b.tip_oid {
            return Err(defect("live tip changed; reselect"));
        }
        if b.fork_frontier.is_empty() {
            return Err(defect("empty fork frontier"));
        }
        if b.fork_confidence == ForkConfidence::Unknown {
            return Err(defect("unknown fork confidence"));
        }
        for f in &b.fork_frontier {
            if !is_valid_hex_oid(f) {
                return Err(defect("invalid frontier OID"));
            }
            if resolve_ref_commit(repo, f)?.is_none() {
                return Err(defect("missing frontier commit"));
            }
            if !is_ancestor(repo, f, &b.tip_oid)? {
                return Err(defect("frontier is not an ancestor"));
            }
        }
        let chain = git(repo, &["rev-list", "--first-parent", &b.tip_oid])?;
        if !chain
            .lines()
            .any(|c| b.fork_frontier.iter().any(|f| f == c))
        {
            return Err(defect("frontier is absent from first-parent lineage"));
        }
        let mut segment = vec![];
        for c in chain.lines() {
            if b.fork_frontier.iter().any(|f| f == c) || is_ancestor(repo, c, dst)? {
                break;
            }
            segment.push(c.to_owned());
        }
        if !b
            .logical_parent
            .as_deref()
            .is_some_and(|p| refs.contains(p))
        {
            roots.push((b.tip_oid.clone(), segment.last().cloned()));
        }
        owned.extend(segment);
    }
    for (tip, oldest) in roots {
        if !owned.contains(&tip) {
            seeds.insert(tip);
        }
        if let Some(c) = oldest
            && let Some(p) = parents(repo, &c)?.first()
            && !owned.contains(p)
        {
            seeds.insert(p.clone());
        }
    }
    let commits = topo(repo, &owned)?;
    let mut entries = seeds.clone();
    let mut external = vec![];
    for c in &commits {
        for (idx, p) in parents(repo, c)?.into_iter().enumerate() {
            if owned.contains(&p) {
                continue;
            }
            let mut entry = idx == 0 || seeds.contains(&p);
            for cut in &cut_off {
                if entry {
                    break;
                }
                entry = is_ancestor(repo, &p, cut)?;
            }
            if entry {
                entries.insert(p);
            } else {
                let hints = git(
                    repo,
                    &["for-each-ref", "--format=%(refname)", "--points-at", &p],
                )?;
                external.push(ExternalMergeEdge {
                    merge_commit_oid: c.clone(),
                    external_parent_oid: p,
                    external_ref_hint: hints.lines().next().map(str::to_owned),
                });
            }
        }
    }
    Ok(OwnedGraph {
        commits,
        entries: topo(repo, &entries)?,
        external,
    })
}
fn rewrite(repo: &RepoContext, oid: &str, parents: &[String]) -> WtResult<String> {
    let meta = git(
        repo,
        &[
            "show",
            "-s",
            "--format=%T%x00%an%x00%ae%x00%aI%x00%cn%x00%ce%x00%cI%x00%B",
            oid,
        ],
    )?;
    let fields: Vec<_> = meta.splitn(8, '\0').collect();
    if fields.len() != 8 {
        return Err(precondition(format!("malformed commit metadata {oid}")));
    }
    let mut args = vec!["-c", "commit.gpgSign=false", "commit-tree", fields[0]];
    for p in parents {
        args.extend(["-p", p]);
    }
    args.extend(["-m", fields[7]]);
    let keys = [
        "GIT_AUTHOR_NAME",
        "GIT_AUTHOR_EMAIL",
        "GIT_AUTHOR_DATE",
        "GIT_COMMITTER_NAME",
        "GIT_COMMITTER_EMAIL",
        "GIT_COMMITTER_DATE",
    ];
    let env: Vec<_> = keys
        .iter()
        .zip(&fields[1..7])
        .map(|(k, v)| (*k, OsStr::new(v)))
        .collect();
    let out = crate::git::run_git(&repo.git_common_dir, &args, &env, Some(&repo.audit))?;
    if !out.success {
        return Err(precondition(format!(
            "commit-tree {oid}: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(out.stdout_trimmed())
}
/// Plan D-1 bridges and preserve D-2 external parents; never change refs or checkouts.
/// A real plan must pass the built-in trial-merge guard before it is returned.
/// ```
/// let _ = vibe_wt::ops_subtree::plan_accumulate_rewrite;
/// ```
pub fn plan_accumulate_rewrite(
    repo: &RepoContext,
    selection: &SubtreeSelection,
    destination_branch: &str,
    dry_run: bool,
) -> WtResult<AccumulatePlan> {
    if dry_run {
        return without_preview_writes(|| plan(repo, selection, destination_branch, true));
    }
    plan(repo, selection, destination_branch, false)
}
fn plan(
    repo: &RepoContext,
    selection: &SubtreeSelection,
    destination: &str,
    dry: bool,
) -> WtResult<AccumulatePlan> {
    let dst = live(repo, destination)?;
    // Validate every branch before creating even the first synthetic object.
    let graph = owned_graph(repo, selection, &dst)?;
    let mut mapped = BTreeMap::<String, String>::new();
    let mut entries = vec![];
    for e in &graph.entries {
        let reused = is_ancestor(repo, e, &dst)?;
        let mut ps = vec![];
        if !reused {
            let mut predecessors = vec![];
            for p in &graph.entries {
                if p != e && is_ancestor(repo, p, e)? {
                    predecessors.push(p);
                }
            }
            let mut maximal = vec![];
            for p in &predecessors {
                let mut covered = false;
                for q in &predecessors {
                    if p != q && is_ancestor(repo, p, q)? {
                        covered = true;
                        break;
                    }
                }
                if !covered {
                    maximal.push(*p);
                }
            }
            for p in &maximal {
                if !ps.contains(&mapped[*p]) {
                    ps.push(mapped[*p].clone());
                }
            }
            let bases = repo.git(&repo.git_common_dir, &["merge-base", "--all", e, &dst])?;
            if !matches!(bases.status_code, Some(0 | 1)) {
                return Err(precondition(format!(
                    "merge-base failed for {e}: {:?}",
                    bases.status_code
                )));
            }
            for b in bases.stdout_trimmed().lines() {
                let mut covered = false;
                for p in &maximal {
                    if is_ancestor(repo, b, p)? {
                        covered = true;
                        break;
                    }
                }
                if !covered && !ps.iter().any(|p| p == b) {
                    ps.push(b.to_owned());
                }
            }
        } else {
            ps = parents(repo, e)?;
        }
        let new = if reused {
            e.clone()
        } else if dry {
            format!("dry-run:entry:{e}")
        } else {
            rewrite(repo, e, &ps)?
        };
        mapped.insert(e.clone(), new.clone());
        entries.push(AccumulateEntryCommit {
            original_entry_oid: e.clone(),
            accumulated_oid: new,
            parent_oids: ps,
            reused_identity: reused,
        });
    }
    let mut rewritten_commits = BTreeMap::new();
    for c in &graph.commits {
        let ps: Vec<_> = parents(repo, c)?
            .into_iter()
            .map(|p| mapped.get(&p).cloned().unwrap_or(p))
            .collect();
        let new = if dry {
            format!("dry-run:commit:{c}")
        } else {
            rewrite(repo, c, &ps)?
        };
        mapped.insert(c.clone(), new.clone());
        rewritten_commits.insert(c.clone(), new);
    }
    let rewritten_tips: Vec<_> = selection
        .branches
        .iter()
        .map(|b| RewrittenBranchTip {
            full_ref: b.full_ref.clone(),
            name: b.name.clone(),
            old_tip_oid: b.tip_oid.clone(),
            new_tip_oid: mapped
                .get(&b.tip_oid)
                .cloned()
                .unwrap_or_else(|| b.tip_oid.clone()),
        })
        .collect();
    if !dry {
        verify_accumulate_trial_merge_guard(repo, &dst, &rewritten_tips)?;
    }
    Ok(AccumulatePlan {
        destination_oid: dst,
        entries,
        rewritten_commits,
        rewritten_tips,
        external_merges: graph.external,
    })
}
/// Refuse any rewrite changing trial-merge status or tree, including malformed Git output.
/// Only the object database is touched by `merge-tree`; the index and checkout are untouched.
/// ```
/// let _ = vibe_wt::ops_subtree::verify_accumulate_trial_merge_guard;
/// ```
pub fn verify_accumulate_trial_merge_guard(
    repo: &RepoContext,
    destination_oid: &str,
    tips: &[RewrittenBranchTip],
) -> WtResult<()> {
    for tip in tips {
        let trial = |oid: &str| {
            repo.git(
                &repo.git_common_dir,
                &[
                    "--git-dir",
                    &repo.git_common_dir.to_string_lossy(),
                    "--no-optional-locks",
                    "merge-tree",
                    "--write-tree",
                    "--allow-unrelated-histories",
                    destination_oid,
                    oid,
                ],
            )
        };
        let old = trial(&tip.old_tip_oid)?;
        let new = trial(&tip.new_tip_oid)?;
        let old_tree = String::from_utf8_lossy(&old.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .to_owned();
        let new_tree = String::from_utf8_lossy(&new.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .to_owned();
        if !matches!(old.status_code, Some(0 | 1))
            || !matches!(new.status_code, Some(0 | 1))
            || !is_valid_hex_oid(&old_tree)
            || !is_valid_hex_oid(&new_tree)
            || old.status_code != new.status_code
            || old_tree != new_tree
        {
            return Err(precondition(format!(
                "{} trial merge into {destination_oid}: old {} status {:?} tree {old_tree:?}; new {} status {:?} tree {new_tree:?}; stderr old {:?}, new {:?}",
                tip.full_ref,
                tip.old_tip_oid,
                old.status_code,
                tip.new_tip_oid,
                new.status_code,
                String::from_utf8_lossy(&old.stderr),
                String::from_utf8_lossy(&new.stderr)
            )));
        }
    }
    Ok(())
}

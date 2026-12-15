specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::accumulate::{branch_ref, git, live, owned_graph};
use super::{SubtreeBy, SubtreeStrategy};
use crate::family::{BranchHome, FamilyDocument, ForkConfidence};
use crate::git::{audit::without_preview_writes, canonicalize_with_parents};
use crate::{RepoContext, WtError, WtResult};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// A selected local branch with live tip and verbatim fork evidence.
/// ```
/// use vibe_wt::ops_subtree::SelectedBranch;
/// fn tip(b: &SelectedBranch) -> &str { &b.tip_oid }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SelectedBranch {
    pub full_ref: String,
    pub name: String,
    pub tip_oid: String,
    pub place_id: Option<String>,
    pub logical_parent: Option<String>,
    pub merge_target: Option<String>,
    pub fork_frontier: Vec<String>,
    pub fork_confidence: ForkConfidence,
    pub has_shelf: bool,
}
/// Selected physical checkout and its observed lock state.
/// ```
/// use vibe_wt::ops_subtree::SelectedPlace;
/// fn busy(p: &SelectedPlace) -> bool { p.is_leased }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SelectedPlace {
    pub place_id: String,
    pub label: String,
    pub path: PathBuf,
    pub parent_place: Option<String>,
    pub attached_branch: Option<String>,
    pub is_leased: bool,
}
/// A logical child remaining outside the selected closure.
/// ```
/// use vibe_wt::ops_subtree::ExternalDependentBranch;
/// fn parent(b: &ExternalDependentBranch) -> &str { &b.parent_in_subtree }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExternalDependentBranch {
    pub full_ref: String,
    pub name: String,
    pub parent_in_subtree: String,
}
/// A live external merge parent that accumulate must retain verbatim.
/// ```
/// use vibe_wt::ops_subtree::ExternalMergeEdge;
/// fn parent(e: &ExternalMergeEdge) -> &str { &e.external_parent_oid }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExternalMergeEdge {
    pub merge_commit_oid: String,
    pub external_parent_oid: String,
    pub external_ref_hint: Option<String>,
}
/// Root-first physical and logical closure; does not mutate the family document.
/// ```
/// use vibe_wt::ops_subtree::SubtreeSelection;
/// fn count(s: &SubtreeSelection) -> usize { s.branches.len() }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SubtreeSelection {
    pub by: SubtreeBy,
    pub root_id: String,
    pub places: Vec<SelectedPlace>,
    pub branches: Vec<SelectedBranch>,
    pub cut_off_ancestor_refs: Vec<String>,
    pub external_dependents: Vec<ExternalDependentBranch>,
}
/// Offline pre-confirmation inventory, including leases and rewrite warnings.
/// ```
/// use vibe_wt::ops_subtree::SubtreePreview;
/// fn count(p: &SubtreePreview) -> usize { p.commit_count }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SubtreePreview {
    pub place_count: usize,
    pub branch_count: usize,
    pub commit_count: usize,
    pub external_dependents: Vec<ExternalDependentBranch>,
    pub external_merges: Vec<ExternalMergeEdge>,
    pub remote_divergence_notices: Vec<String>,
    pub drops_commit_signatures: bool,
    pub accumulate_remerge_warning: Option<String>,
    pub leased_places: Vec<String>,
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "subtree".into(),
        reason: reason.into(),
    }
}
fn home(home: &BranchHome) -> Option<&str> {
    match home {
        BranchHome::Active { place_id } | BranchHome::Deferred { place_id } => Some(place_id),
        _ => None,
    }
}
fn order(edges: &BTreeMap<String, Option<String>>) -> WtResult<Vec<String>> {
    let mut remaining: BTreeSet<_> = edges.keys().cloned().collect();
    let mut result = vec![];
    while !remaining.is_empty() {
        let ready: Vec<_> = remaining
            .iter()
            .filter(|k| !edges[*k].as_ref().is_some_and(|p| remaining.contains(p)))
            .cloned()
            .collect();
        if ready.is_empty() {
            return Err(invalid("cycle in family lineage"));
        }
        for k in ready {
            remaining.remove(&k);
            result.push(k);
        }
    }
    Ok(result)
}
fn extend_descendants(
    ids: &mut BTreeSet<String>,
    ordered: &[String],
    edges: &BTreeMap<String, Option<String>>,
) {
    for k in ordered {
        if edges[k].as_ref().is_some_and(|p| ids.contains(p)) {
            ids.insert(k.clone());
        }
    }
}
fn ancestors(
    start: Option<String>,
    edges: &BTreeMap<String, Option<String>>,
    dst: &str,
    into: &mut Vec<String>,
) {
    let mut cur = start;
    while let Some(k) = cur {
        if k == dst {
            break;
        }
        if !into.contains(&k) {
            into.push(k.clone());
        }
        cur = edges.get(&k).cloned().flatten();
    }
}
/// Resolve the requested closure using live refs and read-only lock inspection.
/// Reject ambiguous selectors, cycles, and destinations inside the closure.
/// ```
/// let _ = vibe_wt::ops_subtree::resolve_subtree_selection;
/// ```
pub fn resolve_subtree_selection(
    repo: &RepoContext,
    doc: &FamilyDocument,
    selector: &str,
    by: SubtreeBy,
    destination_branch: &str,
    include_dependents: bool,
) -> WtResult<SubtreeSelection> {
    without_preview_writes(|| {
        resolve(
            repo,
            doc,
            selector,
            by,
            destination_branch,
            include_dependents,
        )
    })
}
fn resolve(
    repo: &RepoContext,
    doc: &FamilyDocument,
    selector: &str,
    by: SubtreeBy,
    destination: &str,
    include: bool,
) -> WtResult<SubtreeSelection> {
    let dst = branch_ref(destination);
    live(repo, &dst)?;
    let be: BTreeMap<_, _> = doc
        .branches
        .iter()
        .filter(|(k, _)| k.starts_with("refs/heads/"))
        .map(|(k, b)| (k.clone(), b.logical_parent.clone()))
        .collect();
    let pe: BTreeMap<_, _> = doc
        .places
        .iter()
        .map(|(k, p)| (k.clone(), p.parent_place.clone()))
        .collect();
    let bo = order(&be)?;
    let po = order(&pe)?;
    let mut bids = BTreeSet::new();
    let mut pids = BTreeSet::new();
    let mut cut_off = vec![];
    let root_id = match by {
        SubtreeBy::Place => {
            let matches: Vec<_> = doc
                .places
                .values()
                .filter(|p| {
                    p.id == selector
                        || p.label == selector
                        || p.attachment
                            .attached_branch()
                            .is_some_and(|b| branch_ref(b) == branch_ref(selector))
                        || canonicalize_with_parents(Path::new(&p.path))
                            == canonicalize_with_parents(Path::new(selector))
                })
                .collect();
            if matches.len() != 1 {
                return Err(invalid(format!(
                    "place selector {selector:?} matched {} places",
                    matches.len()
                )));
            }
            let root = matches[0];
            pids.insert(root.id.clone());
            extend_descendants(&mut pids, &po, &pe);
            for k in &bo {
                if home(&doc.branches[k].home).is_some_and(|p| pids.contains(p)) {
                    bids.insert(k.clone());
                }
            }
            let mut cur = root.parent_place.as_deref();
            while let Some(id) = cur {
                let Some(p) = doc.places.get(id) else {
                    break;
                };
                if let Some(b) = p.attachment.attached_branch() {
                    let r = branch_ref(b);
                    if r == dst {
                        break;
                    }
                    if !cut_off.contains(&r) {
                        cut_off.push(r);
                    }
                }
                cur = p.parent_place.as_deref();
            }
            root.id.clone()
        }
        SubtreeBy::Branch => {
            let root = branch_ref(selector);
            if !be.contains_key(&root) {
                return Err(invalid(format!("unknown local branch {selector}")));
            }
            bids.insert(root.clone());
            extend_descendants(&mut bids, &bo, &be);
            root
        }
    };
    if include {
        extend_descendants(&mut bids, &bo, &be);
    }
    // Branch selection carries only the active checkout, or a sole deferred home.
    for k in &bids {
        let b = &doc.branches[k];
        if let Some(id) = home(&b.home)
            && let Some(p) = doc.places.get(id)
        {
            let active = p
                .attachment
                .attached_branch()
                .is_some_and(|r| branch_ref(r) == *k);
            let sole = p.attachment.attached_branch().is_none()
                && doc
                    .branches
                    .values()
                    .filter(|b| home(&b.home) == Some(id))
                    .count()
                    == 1;
            if active || sole {
                pids.insert(id.to_owned());
            }
        }
    }
    if bids.contains(&dst)
        || doc
            .branches
            .get(&dst)
            .and_then(|b| home(&b.home))
            .is_some_and(|p| pids.contains(p))
    {
        return Err(invalid(
            "destination is the root or a descendant of the subtree",
        ));
    }
    for k in &bids {
        if !be[k].as_ref().is_some_and(|p| bids.contains(p)) {
            ancestors(be[k].clone(), &be, &dst, &mut cut_off);
        }
    }
    cut_off.retain(|r| !bids.contains(r) && r != &dst);
    let external_dependents = bo
        .iter()
        .filter(|k| !bids.contains(*k))
        .filter_map(|k| {
            let b = &doc.branches[k];
            b.logical_parent
                .as_ref()
                .filter(|p| bids.contains(*p))
                .map(|p| ExternalDependentBranch {
                    full_ref: k.clone(),
                    name: b.name.clone(),
                    parent_in_subtree: p.clone(),
                })
        })
        .collect();
    let mut places = vec![];
    for id in po.iter().filter(|id| pids.contains(*id)) {
        let p = &doc.places[id];
        let path = PathBuf::from(&p.path);
        let (is_leased, _) =
            crate::lease::inspect_worktree_lock_state_readonly(&repo.git_common_dir, &path)?;
        places.push(SelectedPlace {
            place_id: id.clone(),
            label: p.label.clone(),
            path,
            parent_place: p.parent_place.clone(),
            attached_branch: p.attachment.attached_branch().map(str::to_owned),
            is_leased,
        });
    }
    let mut branches = vec![];
    for k in bo.iter().filter(|k| bids.contains(*k)) {
        let b = &doc.branches[k];
        branches.push(SelectedBranch {
            full_ref: k.clone(),
            name: b.name.clone(),
            tip_oid: live(repo, k)?,
            place_id: home(&b.home).map(str::to_owned),
            logical_parent: b.logical_parent.clone(),
            merge_target: b.merge_target.clone(),
            fork_frontier: b.fork_frontier.clone(),
            fork_confidence: b.fork_confidence.clone(),
            has_shelf: b.shelf_id.is_some(),
        });
    }
    Ok(SubtreeSelection {
        by,
        root_id,
        places,
        branches,
        cut_off_ancestor_refs: cut_off,
        external_dependents,
    })
}
/// Build an offline preview from branch-owned commits and cached remote observations.
/// ```
/// let _ = vibe_wt::ops_subtree::build_subtree_preview;
/// ```
pub fn build_subtree_preview(
    repo: &RepoContext,
    doc: &FamilyDocument,
    selection: &SubtreeSelection,
    destination_branch: &str,
    strategy: SubtreeStrategy,
) -> WtResult<SubtreePreview> {
    without_preview_writes(|| {
        let graph = owned_graph(repo, selection, &live(repo, destination_branch)?)?;
        let accumulate = strategy == SubtreeStrategy::Accumulate;
        let mut signed = false;
        if matches!(strategy, SubtreeStrategy::Accumulate | SubtreeStrategy::Own) {
            for c in &graph.commits {
                let raw = git(repo, &["cat-file", "commit", c])?;
                signed |= raw
                    .split("\n\n")
                    .next()
                    .unwrap_or("")
                    .lines()
                    .any(|l| l.starts_with("gpgsig ") || l.starts_with("gpgsig-sha256 "));
            }
        }
        let remote_divergence_notices = selection
            .branches
            .iter()
            .filter_map(|b| {
                let cache = doc.branches.get(&b.full_ref)?.remote_cache.as_ref()?;
                Some(format!(
                    "{}: offline remote observation at {}: {} ({})",
                    b.full_ref,
                    cache.observed_at_ms,
                    cache.tracking_ref.as_deref().unwrap_or("untracked"),
                    if cache.remote_oid.as_ref() == Some(&b.tip_oid) {
                        "same cached tip"
                    } else {
                        "different or unknown cached tip; remote divergence not verified"
                    }
                ))
            })
            .collect();
        let mut leased_places = vec![];
        for p in &selection.places {
            if crate::lease::inspect_worktree_lock_state_readonly(&repo.git_common_dir, &p.path)?.0
            {
                leased_places.push(p.place_id.clone());
            }
        }
        Ok(SubtreePreview { place_count: selection.places.len(), branch_count: selection.branches.len(), commit_count: graph.commits.len(), external_dependents: selection.external_dependents.clone(), external_merges: graph.external, remote_divergence_notices, drops_commit_signatures: signed, accumulate_remerge_warning: accumulate.then(|| "Accumulate makes the subtree independent of cut-off ancestors; later merging those ancestors as-is can conflict.".into()), leased_places })
    })
}

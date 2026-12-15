//! Offline logical branch topology; observations never authorize deletion.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::branch_snapshot::common_git;
use crate::{
    RepoContext, ShelfStore, WtEnv, WtError, WtResult,
    family::{self, BranchHome, BranchRecord, FamilyDocument, FamilyStore, ForkConfidence},
    git,
    ops_remove::gates,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// Display status, not a destructive-operation safety verdict.
/// ```
/// assert_eq!(serde_json::to_string(&vibe_wt::BranchStatusGlyph::RemoteOnly).unwrap(), "\"remote-only\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BranchStatusGlyph {
    Clean,
    Dirty,
    RemoteOnly,
    Missing,
}
/// A logical branch and its physical home. `integrated` is informational only.
/// `dirty_count = None` with a clean filter means unknown, not proven clean;
/// neither that value nor `integrated` ever authorizes deletion.
/// ```
/// let _: Option<vibe_wt::BranchTreeNode> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchTreeNode {
    pub full_ref: String,
    pub name: String,
    pub short_oid: Option<String>,
    pub tip_oid: Option<String>,
    pub is_default: bool,
    pub is_remote: bool,
    pub logical_parent: Option<String>,
    pub merge_target: Option<String>,
    pub home: BranchHome,
    pub place_path: Option<PathBuf>,
    pub place_label: Option<String>,
    pub where_label: String,
    pub status_glyph: BranchStatusGlyph,
    pub has_shelf: bool,
    pub shelf_summary: Option<String>,
    pub dirty_count: Option<usize>,
    pub ahead_of_target: usize,
    pub behind_of_target: usize,
    pub integrated: bool,
    pub has_own_commits: bool,
    pub needs_alignment: bool,
    pub parent_index: Option<usize>,
    pub children: Vec<usize>,
}
/// Deterministically ordered roots and child indexes into one node vector.
/// ```
/// let _: Option<vibe_wt::BranchTreeInventory> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchTreeInventory {
    pub common_dir: PathBuf,
    pub repo_name: String,
    pub default_branch: String,
    pub nodes: Vec<BranchTreeNode>,
    pub roots: Vec<usize>,
}
/// Inspect local and cached remote branches without network or persistent writes.
/// The caller's online setting is intentionally ignored.
/// ```no_run
/// let inventory = vibe_wt::inspect_branch_tree_inventory(std::path::Path::new("."), &vibe_wt::WtEnv::empty())?;
/// assert!(inventory.roots.iter().all(|i| *i < inventory.nodes.len()));
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn inspect_branch_tree_inventory(repo_hint: &Path, _: &WtEnv) -> WtResult<BranchTreeInventory> {
    git::audit::without_preview_writes(|| inspect(repo_hint))
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "branch inventory".into(),
        reason: reason.into(),
    }
}
fn inspect(repo_hint: &Path) -> WtResult<BranchTreeInventory> {
    let repo = RepoContext::discover(repo_hint)?;
    let doc = family::overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
    let default_branch = repo.default_branch_with_offline(true)?.branch;
    let out = common_git(
        &repo,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objectname)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    if !out.success {
        return Err(invalid("cannot enumerate branch refs"));
    }
    let text = std::str::from_utf8(&out.stdout).map_err(|_| invalid("non-UTF-8 branch ref"))?;
    let mut refs = BTreeMap::new();
    for line in text.lines() {
        let (name, oid) = line
            .split_once('\t')
            .ok_or_else(|| invalid("malformed branch ref"))?;
        if name.starts_with("refs/remotes/") && name.ends_with("/HEAD") {
            let symbolic = common_git(&repo, &["symbolic-ref", "--quiet", name])?;
            match symbolic.status_code {
                Some(0) => continue,
                Some(1) => (),
                _ => return Err(invalid("cannot inspect remote HEAD alias")),
            }
        }
        refs.insert(name.to_owned(), oid.to_owned());
    }
    let mut records: BTreeMap<_, _> = doc
        .branches
        .iter()
        .filter(|(k, _)| k.starts_with("refs/heads/"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (name, oid) in &refs {
        if let Some(remote) = name.strip_prefix("refs/remotes/") {
            let Some((_, short)) = remote.split_once('/') else {
                continue;
            };
            if records.contains_key(&family::local_branch_ref(short))
                || refs.contains_key(&family::local_branch_ref(short))
            {
                continue;
            }
        }
        records.entry(name.clone()).or_insert_with(|| BranchRecord {
            full_ref: name.clone(),
            name: family::display_branch_name(name).into(),
            last_tip: Some(oid.clone()),
            logical_parent: None,
            merge_target: None,
            fork_frontier: vec![],
            fork_confidence: ForkConfidence::Unknown,
            home: if name.starts_with("refs/remotes/") {
                BranchHome::RemoteOnly {
                    remote_ref: name.clone(),
                }
            } else {
                BranchHome::Shelved
            },
            shelf_id: None,
            remote_cache: None,
            updated_at_ms: 0,
        });
    }
    let mut nodes = vec![];
    for record in records.values() {
        nodes.push(node(&repo, &doc, record, &refs, &default_branch)?);
    }
    let roots = link_tree(&mut nodes);
    Ok(BranchTreeInventory {
        common_dir: repo.git_common_dir,
        repo_name: repo.repo_name,
        default_branch,
        nodes,
        roots,
    })
}
fn remote_label(full_ref: &str) -> String {
    let remote = full_ref
        .strip_prefix("refs/remotes/")
        .unwrap_or(full_ref)
        .split('/')
        .next()
        .unwrap_or("");
    format!("remote ({remote})")
}
fn node(
    repo: &RepoContext,
    doc: &FamilyDocument,
    record: &BranchRecord,
    refs: &BTreeMap<String, String>,
    default: &str,
) -> WtResult<BranchTreeNode> {
    let is_remote = record.full_ref.starts_with("refs/remotes/");
    let is_default = !is_remote && record.full_ref == family::local_branch_ref(default);
    let tip_oid = refs.get(&record.full_ref).cloned();
    let place = match &record.home {
        BranchHome::Active { place_id } | BranchHome::Deferred { place_id } => {
            doc.places.get(place_id)
        }
        _ => None,
    };
    let place_path = place.map(|p| PathBuf::from(&p.path));
    let place_label = place
        .filter(|p| !p.label.is_empty())
        .map(|p| p.label.clone());
    let where_label = match &record.home {
        BranchHome::Active { place_id } | BranchHome::Deferred { place_id } => {
            let prefix = if matches!(record.home, BranchHome::Active { .. }) {
                "open"
            } else {
                "deferred"
            };
            let label = place_label
                .as_ref()
                .map(|l| format!(" ({l})"))
                .unwrap_or_default();
            format!("{prefix} in {place_id}{label}")
        }
        BranchHome::Shelved => "shelved".into(),
        BranchHome::RemoteOnly { remote_ref } => remote_label(remote_ref),
    };
    let shelf_summary = record.shelf_id.as_ref().map(|id| {
        match ShelfStore::new(&repo.git_common_dir).read_manifest(id) {
            Ok(m) => [
                ("staged", &m.staged_entries),
                ("working", &m.working_entries),
                ("untracked", &m.untracked_entries),
            ]
            .into_iter()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
            .join(" + "),
            Err(_) => "unreadable shelf".into(),
        }
    });
    let has_shelf = shelf_summary.is_some();
    let mut dirty_count = None;
    let mut status_glyph = if has_shelf {
        BranchStatusGlyph::Dirty
    } else {
        BranchStatusGlyph::Clean
    };
    if is_remote {
        status_glyph = BranchStatusGlyph::RemoteOnly;
    } else if matches!(record.home, BranchHome::Active { .. }) {
        match place_path.as_deref().filter(|p| p.exists()) {
            None => status_glyph = BranchStatusGlyph::Missing,
            Some(path) => {
                if !git::worktree_has_active_clean_filter(path)? {
                    let count = gates::dirty_files_porcelain_z(repo, path)?.len();
                    dirty_count = Some(count);
                    if count > 0 {
                        status_glyph = BranchStatusGlyph::Dirty;
                    }
                }
            }
        }
    }
    let merge_target = record
        .merge_target
        .clone()
        .or_else(|| (!is_default && !is_remote).then(|| default.into()));
    let target_oid = merge_target.as_ref().and_then(|t| {
        refs.get(t)
            .or_else(|| refs.get(&family::local_branch_ref(t)))
            .or_else(|| refs.get(&format!("refs/remotes/{t}")))
    });
    let mut ahead_of_target = 0;
    let mut behind_of_target = 0;
    let mut integrated = false;
    if !is_remote && let (Some(tip), Some(target)) = (&tip_oid, target_oid) {
        let out = common_git(
            repo,
            &[
                "rev-list",
                "--left-right",
                "--count",
                &format!("{target}...{tip}"),
            ],
        )?;
        if out.success {
            let counts = out.stdout_trimmed();
            let mut fields = counts.split_whitespace();
            behind_of_target = fields
                .next()
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| invalid("invalid behind count"))?;
            ahead_of_target = fields
                .next()
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| invalid("invalid ahead count"))?;
            if !is_default {
                integrated = ahead_of_target == 0
                    || common_git(repo, &["merge-base", "--is-ancestor", tip, target])
                        .is_ok_and(|o| o.status_code == Some(0));
            }
        }
    }
    let has_own_commits = ahead_of_target > 0
        || tip_oid
            .as_ref()
            .is_some_and(|t| !record.fork_frontier.is_empty() && !record.fork_frontier.contains(t));
    Ok(BranchTreeNode {
        full_ref: record.full_ref.clone(),
        name: record.name.clone(),
        short_oid: tip_oid.as_ref().map(|s| s.chars().take(7).collect()),
        tip_oid,
        is_default,
        is_remote,
        logical_parent: record.logical_parent.clone(),
        merge_target,
        home: record.home.clone(),
        place_path,
        place_label,
        where_label,
        status_glyph,
        has_shelf,
        shelf_summary,
        dirty_count,
        ahead_of_target,
        behind_of_target,
        integrated,
        has_own_commits,
        needs_alignment: matches!(record.fork_confidence, ForkConfidence::Rewritten),
        parent_index: None,
        children: vec![],
    })
}
fn link_tree(nodes: &mut [BranchTreeNode]) -> Vec<usize> {
    let refs: BTreeMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.full_ref.clone(), i))
        .collect();
    for n in nodes.iter_mut() {
        n.parent_index = n
            .logical_parent
            .as_ref()
            .and_then(|p| {
                refs.get(p)
                    .or_else(|| refs.get(&family::local_branch_ref(p)))
            })
            .copied();
    }
    for i in 0..nodes.len() {
        let mut visited = BTreeSet::from([i]);
        let mut cursor = nodes[i].parent_index;
        while let Some(p) = cursor {
            if !visited.insert(p) {
                nodes[i].parent_index = None;
                break;
            }
            cursor = nodes[p].parent_index;
        }
    }
    let mut roots = vec![];
    for i in 0..nodes.len() {
        if let Some(parent) = nodes[i].parent_index {
            nodes[parent].children.push(i);
        } else {
            roots.push(i);
        }
    }
    let keys: Vec<_> = nodes
        .iter()
        .map(|n| (!n.is_default, n.is_remote, n.name.clone()))
        .collect();
    roots.sort_by_key(|i| &keys[*i]);
    for n in nodes {
        n.children.sort_by_key(|i| &keys[*i]);
    }
    roots
}

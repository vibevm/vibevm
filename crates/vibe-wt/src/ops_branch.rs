#![deny(unsafe_code)]
//! Offline branch inventory and journal-backed local mutations.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod tx;
use crate::ops_merge::resolve_ref_commit;
use crate::{family::*, ops_journal::branch_payload::*, ops_journal::*, *};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub use tx::*;
/// A local or cached remote branch observation.
/// ```
/// use vibe_wt::BranchListEntry;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchListEntry {
    pub full_ref: String,
    pub name: String,
    pub tip_oid: Option<String>,
    pub home: BranchHome,
    pub place_label: Option<String>,
    pub logical_parent: Option<String>,
    pub merge_target: Option<String>,
    pub fork_frontier: Vec<String>,
    pub fork_confidence: ForkConfidence,
    pub shelf_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shelf_layers: Vec<String>,
    #[serde(default)]
    pub has_own_commits: bool,
    pub integrated: bool,
    pub remote_cache: Option<RemoteObservation>,
}
/// Zero-write branch inventory.
/// ```
/// use vibe_wt::BranchListReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchListReport {
    pub default_branch: String,
    pub branches: Vec<BranchListEntry>,
}
/// Mutation receipt with inverse operation identity.
/// ```
/// use vibe_wt::BranchActionReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchActionReport {
    pub action: String,
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_oid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical_parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fork_frontier: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserved_shelf_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_id: Option<String>,
    pub dry_run: bool,
}
pub(crate) fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "branch".into(),
        reason: reason.into(),
    }
}
pub(crate) fn resolve_known_branch_key(d: &FamilyDocument, input: &str) -> WtResult<String> {
    [
        input.to_owned(),
        local_branch_ref(input),
        format!("refs/remotes/{input}"),
    ]
    .into_iter()
    .find(|k| d.branches.contains_key(k))
    .ok_or_else(|| invalid(format!("unknown branch `{input}`")))
}
fn effective_target(d: &FamilyDocument, b: &BranchRecord, default: &str) -> String {
    b.merge_target.clone().unwrap_or_else(|| {
        if d.branches.contains_key(&local_branch_ref(default)) {
            local_branch_ref(default)
        } else {
            format!("refs/remotes/origin/{default}")
        }
    })
}
fn integrated(
    repo: &RepoContext,
    d: &FamilyDocument,
    b: &BranchRecord,
    default: &str,
) -> WtResult<bool> {
    let Some(tip) = &b.last_tip else {
        return Ok(false);
    };
    let target = effective_target(d, b, default);
    if b.full_ref == target {
        return Ok(true);
    }
    let Some(target_oid) = resolve_ref_commit(repo, &target)? else {
        return Ok(false);
    };
    if b.full_ref.starts_with("refs/heads/")
        && target.starts_with("refs/heads/")
        && resolve_ref_commit(repo, &b.full_ref)?.is_some()
    {
        return Ok(
            check_branch_integration(repo, &b.name, display_branch_name(&target))?
                .commits_reachable(),
        );
    }
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--no-optional-locks",
            "merge-base",
            "--is-ancestor",
            tip,
            &target_oid,
        ],
    )?;
    match out.status_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        code => Err(WtError::Git {
            args: "merge-base --is-ancestor".into(),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            code,
        }),
    }
}
/// Enumerate offline observations without initializing metadata.
/// ```
/// let _ = vibe_wt::run_branch_list;
/// ```
pub fn run_branch_list(
    cwd: &Path,
    _: &WtEnv,
    shelved: bool,
    unmerged: bool,
) -> WtResult<BranchListReport> {
    git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(cwd)?;
        let d = overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
        let default = repo.default_branch_with_offline(true)?.branch;
        let mut branches = vec![];
        for b in d.branches.values() {
            let integrated = integrated(&repo, &d, b, &default)?;
            if (shelved
                && b.shelf_id.is_none()
                && !matches!(b.home, BranchHome::Shelved | BranchHome::Deferred { .. }))
                || (unmerged && integrated)
            {
                continue;
            }
            let place_label = match &b.home {
                BranchHome::Active { place_id } | BranchHome::Deferred { place_id } => {
                    d.places.get(place_id).map(|p| p.label.clone())
                }
                _ => None,
            };
            let target_oid = resolve_ref_commit(&repo, &effective_target(&d, b, &default))?;
            let has_own_commits = b.last_tip.as_ref().is_some_and(|tip| {
                !(b.fork_frontier.contains(tip)
                    || (b.fork_frontier.is_empty() && Some(tip) == target_oid.as_ref()))
            });
            let mut shelf_layers = vec![];
            if let Some(id) = &b.shelf_id {
                let m = ShelfStore::new(&repo.git_common_dir).read_manifest(id)?;
                for (name, entries) in [
                    ("staged", &m.staged_entries),
                    ("working", &m.working_entries),
                    ("untracked", &m.untracked_entries),
                ] {
                    if !entries.is_empty() {
                        shelf_layers.push(name.into());
                    }
                }
            }
            branches.push(BranchListEntry {
                full_ref: b.full_ref.clone(),
                name: b.name.clone(),
                tip_oid: b.last_tip.clone(),
                home: b.home.clone(),
                place_label,
                logical_parent: b.logical_parent.clone(),
                merge_target: b.merge_target.clone(),
                fork_frontier: b.fork_frontier.clone(),
                fork_confidence: b.fork_confidence.clone(),
                shelf_id: b.shelf_id.clone(),
                shelf_layers,
                has_own_commits,
                integrated,
                remote_cache: b.remote_cache.clone(),
            });
        }
        Ok(BranchListReport {
            default_branch: default,
            branches,
        })
    })
}
pub(crate) fn edges(d: &FamilyDocument, key: &str) -> Vec<BranchEdgeSnapshot> {
    d.branches
        .values()
        .filter(|b| {
            b.logical_parent.as_deref() == Some(key) || b.merge_target.as_deref() == Some(key)
        })
        .map(|b| BranchEdgeSnapshot {
            child_full_ref: b.full_ref.clone(),
            logical_parent: b.logical_parent.clone(),
            merge_target: b.merge_target.clone(),
        })
        .collect()
}
pub(crate) fn checkout(repo: &RepoContext, names: &[&str]) -> WtResult<Option<PathBuf>> {
    let wts = repo.list_worktrees()?;
    let mut hits = wts
        .into_iter()
        .filter(|w| !w.is_prunable && w.branch.as_deref().is_some_and(|b| names.contains(&b)));
    let first = hits.next().map(|w| w.path);
    if hits.next().is_some() {
        return Err(invalid("multiple branch checkouts"));
    }
    Ok(first)
}
pub(crate) fn unoccupied(repo: &RepoContext, name: &str) -> WtResult<()> {
    if checkout(repo, &[name])?.is_some()
        || crate::ops_remove::unmerged::read_bare_head_branch_ref(repo)?.as_deref()
            == Some(&local_branch_ref(name))
    {
        return Err(gate(
            &repo.git_common_dir,
            "branch-delete",
            format!("branch `{name}` is checked out"),
        ));
    }
    Ok(())
}
fn receipt(m: &PendingBranchOpMarker, dry: bool) -> BranchActionReport {
    use PendingBranchOpAction::*;
    let (action, branch, before, tip, backup, shelf, parent, target) = match &m.action {
        Create {
            name,
            base_oid,
            logical_parent,
            merge_target,
        } => (
            "create",
            local_branch_ref(name),
            None,
            Some(base_oid.clone()),
            None,
            None,
            logical_parent.clone(),
            merge_target.clone(),
        ),
        Rename {
            old_name,
            new_name,
            tip_oid,
            before_record,
            ..
        } => (
            "rename",
            local_branch_ref(new_name),
            Some(local_branch_ref(old_name)),
            Some(tip_oid.clone()),
            None,
            before_record.shelf_id.clone(),
            before_record.logical_parent.clone(),
            before_record.merge_target.clone(),
        ),
        Delete {
            name,
            tip_oid,
            backup_ref,
            preserved_shelf_id,
            ..
        } => (
            "delete",
            local_branch_ref(name),
            None,
            Some(tip_oid.clone()),
            Some(backup_ref.clone()),
            preserved_shelf_id.clone(),
            None,
            None,
        ),
        SetTarget {
            branch_key,
            target_key,
            also_parent,
            before_record,
        } => (
            "set-target",
            branch_key.clone(),
            None,
            before_record.last_tip.clone(),
            None,
            before_record.shelf_id.clone(),
            if *also_parent {
                Some(target_key.clone())
            } else {
                before_record.logical_parent.clone()
            },
            Some(target_key.clone()),
        ),
        Adopt {
            branch_key,
            parent_key,
            also_target,
            before_record,
            ..
        } => (
            "adopt",
            branch_key.clone(),
            None,
            before_record.last_tip.clone(),
            None,
            before_record.shelf_id.clone(),
            Some(parent_key.clone()),
            if *also_target {
                Some(parent_key.clone())
            } else {
                before_record.merge_target.clone()
            },
        ),
    };
    BranchActionReport {
        action: action.into(),
        branch,
        previous_branch: before,
        tip_oid: tip,
        logical_parent: parent,
        merge_target: target,
        fork_frontier: vec![],
        backup_ref: backup,
        preserved_shelf_id: shelf,
        undo_id: (!dry).then(|| m.op_id.clone()),
        dry_run: dry,
    }
}
fn execute_pending(
    repo: &RepoContext,
    store: &FamilyStore,
    lock: &JournalLockGuard,
    m: &PendingBranchOpMarker,
) -> WtResult<BranchActionReport> {
    use PendingBranchOpAction::*;
    let common = &repo.git_common_dir;
    let mut r = receipt(m, false);
    let (verb, payload) = match &m.action {
        Create {
            name,
            base_oid,
            logical_parent,
            merge_target,
        } => {
            match resolve_ref_commit(repo, &local_branch_ref(name))? {
                None => {
                    repo.git_checked(
                        common,
                        &[
                            "update-ref",
                            "--no-deref",
                            &local_branch_ref(name),
                            base_oid,
                            "",
                        ],
                    )?;
                }
                Some(oid) if &oid == base_oid => (),
                _ => return Err(invalid("created branch moved during recovery")),
            }
            record_created_branch(
                store,
                name,
                base_oid,
                logical_parent.as_deref(),
                merge_target.as_deref(),
            )?;
            (
                JournalVerb::BranchCreate,
                BranchUndoPayload::Create {
                    branch: name.clone(),
                    created_oid: base_oid.clone(),
                },
            )
        }
        Rename {
            old_name,
            new_name,
            tip_oid,
            before_record,
            prior_child_edges,
            attached_place_id,
            checked_out_path,
        } => {
            if resolve_ref_commit(repo, &local_branch_ref(old_name))?.is_some() {
                if resolve_ref_commit(repo, &local_branch_ref(new_name))?.is_some() {
                    return Err(invalid("rename destination already exists"));
                }
                repo.git_checked(
                    checked_out_path.as_deref().unwrap_or(common),
                    &["branch", "-m", old_name, new_name],
                )?;
            } else if resolve_ref_commit(repo, &local_branch_ref(new_name))?.is_none() {
                return Err(invalid("both rename refs missing"));
            }
            record_renamed_branch_idempotent(
                store,
                old_name,
                new_name,
                before_record,
                prior_child_edges,
            )?;
            (
                JournalVerb::BranchRename,
                BranchUndoPayload::Rename {
                    old_branch: old_name.clone(),
                    new_branch: new_name.clone(),
                    tip_oid: tip_oid.clone(),
                    before_record: before_record.clone(),
                    prior_child_edges: prior_child_edges.clone(),
                    attached_place_id: attached_place_id.clone(),
                },
            )
        }
        Delete {
            name,
            tip_oid,
            backup_ref,
            before_record,
            prior_child_edges,
            ..
        } => {
            if resolve_ref_commit(repo, &local_branch_ref(name))?.is_some() {
                crate::ops_remove::branch_delete::delete_proven(repo, name, tip_oid)?;
            }
            record_deleted_branch(store, name)?;
            (
                JournalVerb::BranchDelete,
                BranchUndoPayload::Delete {
                    branch: name.clone(),
                    tip_oid: tip_oid.clone(),
                    backup_ref: backup_ref.clone(),
                    before_record: before_record.clone(),
                    prior_child_edges: prior_child_edges.clone(),
                },
            )
        }
        SetTarget {
            branch_key,
            target_key,
            also_parent,
            before_record,
        } => {
            let (_, after_record) = record_branch_target_or_adopt(
                store,
                branch_key,
                also_parent.then(|| Some(target_key.clone())),
                Some(Some(target_key.clone())),
                None,
            )?;
            (
                JournalVerb::BranchSetTarget,
                BranchUndoPayload::Metadata {
                    branch_full_ref: branch_key.clone(),
                    before_record: before_record.clone(),
                    after_record,
                },
            )
        }
        Adopt {
            branch_key,
            parent_key,
            also_target,
            new_frontier,
            before_record,
        } => {
            let (_, after_record) = record_branch_target_or_adopt(
                store,
                branch_key,
                Some(Some(parent_key.clone())),
                also_target.then(|| Some(parent_key.clone())),
                new_frontier.clone(),
            )?;
            (
                JournalVerb::BranchAdopt,
                BranchUndoPayload::Metadata {
                    branch_full_ref: branch_key.clone(),
                    before_record: before_record.clone(),
                    after_record,
                },
            )
        }
    };
    let mut e = JournalEntry::new(verb, true, human_summary(&m.action));
    e.op_id = m.op_id.clone();
    e.idempotency_key = Some(m.idempotency_key.clone());
    e.branch_payload = Some(payload);
    e.backup_refs.extend(r.backup_ref.clone());
    // Freeze timestamps in metadata payloads across append-before-clear retries.
    if let Some(old) = list_entries(common)?
        .into_iter()
        .find(|e| e.op_id == m.op_id)
    {
        e = old;
    }
    append_entry_locked(common, lock, &e)?;
    clear_pending_branch_op(common)?;
    if let Some(b) = store.read()?.branches.get(&r.branch) {
        r.logical_parent = b.logical_parent.clone();
        r.merge_target = b.merge_target.clone();
        r.fork_frontier = b.fork_frontier.clone();
        r.tip_oid = b.last_tip.clone();
    }
    Ok(r)
}

fn human_summary(action: &PendingBranchOpAction) -> String {
    use PendingBranchOpAction::*;
    match action {
        Create { name, .. } => format!("created branch {name}"),
        Rename {
            old_name, new_name, ..
        } => format!("renamed branch {old_name} to {new_name}"),
        Delete { name, .. } => format!("deleted branch {name}"),
        SetTarget {
            branch_key,
            target_key,
            ..
        } => format!(
            "set merge target of {} to {}",
            display_branch_name(branch_key),
            display_branch_name(target_key)
        ),
        Adopt {
            branch_key,
            parent_key,
            ..
        } => format!(
            "adopted branch {}, parent {}",
            display_branch_name(branch_key),
            display_branch_name(parent_key)
        ),
    }
}

//! Admission is repeated under the journal lock after acquiring endpoint leases.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
const WAIT: &str = "wait for the active agent to finish";
fn run(
    cwd: &Path,
    env: &WtEnv,
    dry: bool,
    caller: PendingCaller<'_>,
    prepare: impl FnOnce(&RepoContext, &FamilyDocument, bool) -> WtResult<PendingBranchOpAction>,
) -> WtResult<BranchActionReport> {
    let repo = git::audit::without_preview_writes(|| RepoContext::discover(cwd))?;
    let common = &repo.git_common_dir;
    let pre = check_pending_admission_readonly(common, caller)?;
    let path = git::audit::without_preview_writes(|| match caller {
        PendingCaller::BranchRename { old_name, new_name } => {
            checkout(&repo, &[old_name, new_name])
        }
        _ => Ok(None),
    })?;
    let store = FamilyStore::new(common);
    if dry {
        return git::audit::without_preview_writes(|| {
            if let Some(p) = &path {
                lease::ensure_unleased_or_owned_readonly(common, p, env, WAIT)?;
            }
            let m = if let PendingAdmission::ResumeBranchOp(m) = pre {
                *m
            } else {
                PendingBranchOpMarker {
                    op_id: String::new(),
                    idempotency_key: String::new(),
                    action: prepare(&repo, &overlay_live_inventory(&store)?, true)?,
                }
            };
            Ok(receipt(&m, true))
        });
    }
    let _lease = path
        .as_deref()
        .map(|p| {
            lease::acquire_owner_serialized_lease_guard(
                common,
                p,
                env,
                lease::OWNER_SYNC_WAIT,
                WAIT,
            )
        })
        .transpose()?;
    let lock = acquire_journal_lock(common)?;
    let admission = check_pending_admission_readonly(common, caller)?;
    ensure_initialized(common)?;
    let marker = match admission {
        PendingAdmission::ResumeBranchOp(m) => *m,
        PendingAdmission::Fresh => {
            let action = prepare(&repo, &overlay_live_inventory(&store)?, false)?;
            let op_id = next_op_id();
            let m = PendingBranchOpMarker {
                idempotency_key: format!("branch:{op_id}"),
                op_id,
                action,
            };
            write_pending_branch_op(common, &m)?;
            m
        }
        _ => return Err(invalid("unexpected checkout recovery admission")),
    };
    execute_pending(&repo, &store, &lock, &marker)
}
fn local(name: &str) -> WtResult<()> {
    validate_branch_name(name)?;
    if name.starts_with("refs/") || !is_valid_literal_branch_name(name) {
        return Err(invalid("expected a literal local branch name"));
    }
    Ok(())
}
fn record<'a>(d: &'a FamilyDocument, key: &str) -> WtResult<&'a BranchRecord> {
    d.branches
        .get(key)
        .ok_or_else(|| invalid(format!("unknown branch `{key}`")))
}
fn required_tip(repo: &RepoContext, key: &str) -> WtResult<String> {
    resolve_ref_commit(repo, key)?.ok_or_else(|| invalid(format!("missing branch `{key}`")))
}
/// Create a local ref with explicit recorded lineage.
/// ```
/// let _ = vibe_wt::run_branch_create;
/// ```
pub fn run_branch_create(
    cwd: &Path,
    env: &WtEnv,
    name: &str,
    base: Option<&str>,
    target: Option<&str>,
    dry: bool,
) -> WtResult<BranchActionReport> {
    local(name)?;
    run(
        cwd,
        env,
        dry,
        PendingCaller::BranchCreate { name },
        |r, d, _| {
            if resolve_ref_commit(r, &local_branch_ref(name))?.is_some() {
                return Err(invalid("branch already exists"));
            }
            let default = r.default_branch_with_offline(true)?.branch;
            let attached = r
                .worktree_root
                .as_deref()
                .and_then(|p| d.places.values().find(|w| Path::new(&w.path) == p))
                .and_then(|p| p.attachment.attached_branch());
            let base = base
                .map(|b| if b == "^" { default.as_str() } else { b })
                .unwrap_or_else(|| {
                    attached.unwrap_or(if r.worktree_root.is_some() {
                        "HEAD"
                    } else {
                        &default
                    })
                });
            validate_branch_name(base)?;
            let parent = resolve_known_branch_key(d, base).ok();
            let base_oid = r.git_checked(
                r.worktree_root.as_deref().unwrap_or(&r.git_common_dir),
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{base}^{{commit}}"),
                ],
            )?;
            let target = target
                .map(|t| resolve_known_branch_key(d, t))
                .transpose()?
                .or_else(|| parent.clone());
            Ok(PendingBranchOpAction::Create {
                name: name.into(),
                base_oid,
                logical_parent: parent,
                merge_target: target,
            })
        },
    )
}
/// Rename locally, preserving the physical label and branch lineage.
/// ```
/// let _ = vibe_wt::run_branch_rename;
/// ```
pub fn run_branch_rename(
    cwd: &Path,
    env: &WtEnv,
    old: &str,
    new: &str,
    dry: bool,
) -> WtResult<BranchActionReport> {
    local(old)?;
    local(new)?;
    run(
        cwd,
        env,
        dry,
        PendingCaller::BranchRename {
            old_name: old,
            new_name: new,
        },
        |r, d, _| {
            if resolve_ref_commit(r, &local_branch_ref(new))?.is_some() {
                return Err(invalid("rename destination already exists"));
            }
            let key = local_branch_ref(old);
            let b = record(d, &key)?.clone();
            let id = match &b.home {
                BranchHome::Active { place_id } => Some(place_id.clone()),
                _ => None,
            };
            Ok(PendingBranchOpAction::Rename {
                old_name: old.into(),
                new_name: new.into(),
                tip_oid: required_tip(r, &key)?,
                before_record: b,
                prior_child_edges: edges(d, &key),
                attached_place_id: id,
                checked_out_path: checkout(r, &[old])?,
            })
        },
    )
}
/// Delete only an unoccupied ref, retaining a recovery ref and private shelf.
/// ```
/// let _ = vibe_wt::run_branch_delete;
/// ```
pub fn run_branch_delete(
    cwd: &Path,
    env: &WtEnv,
    name: &str,
    force: bool,
    dry: bool,
) -> WtResult<BranchActionReport> {
    local(name)?;
    run(
        cwd,
        env,
        dry,
        PendingCaller::BranchDelete { name },
        |r, d, preview| {
            unoccupied(r, name)?;
            let default = r.default_branch_with_offline(true)?.branch;
            if name == default && !force {
                return Err(invalid("cannot delete default branch without -D"));
            }
            let key = local_branch_ref(name);
            let b = record(d, &key)?.clone();
            let tip = required_tip(r, &key)?;
            if !force && b.shelf_id.is_some() {
                return Err(gate(
                    &r.git_common_dir,
                    "branch-has-shelf",
                    "branch has shelved uncommitted work; reopen it or pass -D (retaining its shelf for vwt undo)",
                ));
            }
            if !force && !integrated(r, d, &b, &default)? {
                return Err(gate(
                    &r.git_common_dir,
                    "branch-unmerged",
                    "branch is not integrated; pass -D to force delete with a backup ref",
                ));
            }
            let backup = if preview {
                format!(
                    "refs/vwt/backup/{}/dry-run",
                    backup_refs::encode_branch_component(name)
                )
            } else {
                backup_refs::create_unified_backup_ref_at_common(&r.git_common_dir, name, &tip)?
            };
            Ok(PendingBranchOpAction::Delete {
                name: name.into(),
                tip_oid: tip,
                backup_ref: backup,
                force_delete: force,
                preserved_shelf_id: b.shelf_id.clone(),
                before_record: Some(b),
                prior_child_edges: edges(d, &key),
            })
        },
    )
}
fn metadata_preflight(
    d: &FamilyDocument,
    branch: &str,
    other: &str,
    parent: bool,
    target: bool,
) -> WtResult<(String, String, BranchRecord)> {
    let key = local_branch_ref(branch);
    let to = resolve_known_branch_key(d, other)?;
    let before = record(d, &key)?.clone();
    if matches!(before.home, BranchHome::RemoteOnly { .. }) {
        return Err(invalid("cannot mutate lineage of remote-only branch"));
    }
    let mut trial = d.clone();
    let b = trial
        .branches
        .get_mut(&key)
        .ok_or_else(|| invalid("unknown branch"))?;
    if parent {
        b.logical_parent = Some(to.clone());
    }
    if target {
        b.merge_target = Some(to.clone());
    }
    trial.validate()?;
    Ok((key, to, before))
}
/// Set a merge target independently from the logical parent.
/// ```
/// let _ = vibe_wt::run_branch_set_target;
/// ```
pub fn run_branch_set_target(
    cwd: &Path,
    env: &WtEnv,
    branch: &str,
    target: &str,
    parent: bool,
    dry: bool,
) -> WtResult<BranchActionReport> {
    local(branch)?;
    run(
        cwd,
        env,
        dry,
        PendingCaller::BranchSetTarget {
            branch_key: branch,
            target_key: target,
        },
        |_, d, _| {
            let (branch_key, target_key, before_record) =
                metadata_preflight(d, branch, target, parent, true)?;
            Ok(PendingBranchOpAction::SetTarget {
                branch_key,
                target_key,
                also_parent: parent,
                before_record,
            })
        },
    )
}
/// Adopt a logical parent, recomputing the frontier only when requested or absent.
/// ```
/// let _ = vibe_wt::run_branch_adopt;
/// ```
pub fn run_branch_adopt(
    cwd: &Path,
    env: &WtEnv,
    branch: &str,
    parent: &str,
    target: bool,
    recompute: bool,
    dry: bool,
) -> WtResult<BranchActionReport> {
    local(branch)?;
    run(
        cwd,
        env,
        dry,
        PendingCaller::BranchAdopt {
            branch_key: branch,
            parent_key: parent,
        },
        |r, d, _| {
            let (key, to, before) = metadata_preflight(d, branch, parent, true, target)?;
            let frontier = if recompute || before.fork_frontier.is_empty() {
                let out = r.git(&r.git_common_dir, &["merge-base", "--all", &key, &to])?;
                Some(match out.status_code {
                    Some(0) => (
                        out.stdout_trimmed().lines().map(str::to_owned).collect(),
                        ForkConfidence::Inferred,
                    ),
                    Some(1) => (vec![], ForkConfidence::Unknown),
                    code => {
                        return Err(WtError::Git {
                            args: "merge-base --all".into(),
                            stderr: String::from_utf8_lossy(&out.stderr).into(),
                            code,
                        });
                    }
                })
            } else {
                None
            };
            Ok(PendingBranchOpAction::Adopt {
                branch_key: key,
                parent_key: to,
                also_target: target,
                new_frontier: frontier,
                before_record: before,
            })
        },
    )
}

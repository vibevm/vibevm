//! Switch the branch in a physical place, retaining place-owned state.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::target::attached;
use super::*;
use crate::git::audit::without_preview_writes as preview;
use crate::ops_merge::resolve_ref_commit;
use crate::ops_remove::gates::dirty_files_porcelain_z;
use crate::{family::*, ops_journal::branch_payload::*, ops_journal::*};
use in_place_tx::{drive_pending_in_place_state_machine, preflight_no_ignored_tree_clobber};
/// Explicit options for a local in-place branch switch.
/// ```
/// use vibe_wt::InPlaceSwitchOptions;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InPlaceSwitchOptions {
    pub target: String,
    pub in_place: Option<String>,
    pub create: bool,
    pub base: Option<String>,
    pub execute: Vec<String>,
    pub no_cd: bool,
    pub yes: bool,
    pub is_tty: bool,
}
/// Pure preview of the same place and branch selection.
/// ```
/// use vibe_wt::InPlaceSwitchDryRunReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InPlaceSwitchDryRunReport {
    pub in_place: bool,
    pub place_id: String,
    pub place_label: String,
    pub target_path: PathBuf,
    pub cd_path: Option<PathBuf>,
    pub previous_branch: Option<String>,
    pub branch: String,
    pub would_create_branch: bool,
    pub would_shelve_current: bool,
    pub would_unshelve_target_shelf_id: Option<String>,
    pub slot: Option<u32>,
    pub resource_state_warning: Option<String>,
    pub would_execute: Vec<String>,
    pub dry_run: bool,
}
/// Completed switch receipt, including the inverse operation ID.
/// ```
/// use vibe_wt::InPlaceSwitchReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InPlaceSwitchReport {
    pub in_place: bool,
    pub noop: bool,
    pub place_id: String,
    pub place_label: String,
    pub display_coordinate: String,
    pub target_path: PathBuf,
    pub cd_path: Option<PathBuf>,
    pub previous_branch: Option<String>,
    pub branch: String,
    pub branch_created: bool,
    pub shelved_previous_shelf_id: Option<String>,
    pub unshelved_paths: usize,
    pub slot: Option<u32>,
    pub resource_state_warning: Option<String>,
    pub executed_exit_code: Option<i32>,
    pub undo_id: Option<String>,
}
struct Plan {
    repo: RepoContext,
    doc: FamilyDocument,
    place: PlaceRecord,
    path: PathBuf,
    target: String,
    cfg: ResolvedConfig,
    slot: Option<u32>,
    cd: Option<PathBuf>,
    default: String,
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "target".into(),
        reason: reason.into(),
    }
}
fn resolve_target(
    r: &RepoContext,
    path: &Path,
    o: &InPlaceSwitchOptions,
    default: &str,
) -> WtResult<String> {
    if o.create && matches!(o.target.as_str(), "^" | "@" | "-") {
        return Err(WtError::InvalidBranchName {
            name: o.target.clone(),
            reason: "cannot create shortcut branch".into(),
        });
    }
    match o.target.as_str() {
        "^" => Ok(default.into()),
        "@" => attached(r, path)?.ok_or_else(|| {
            invalid(format!(
                "place `{}` is in detached HEAD state; `@` requires an attached branch",
                path.display()
            ))
        }),
        "-" => {
            let log = r.git_checked(
                path,
                &["--no-optional-locks", "log", "-g", "--format=%gs", "HEAD"],
            )?;
            let from = log
                .lines()
                .find_map(|s| {
                    s.strip_prefix("checkout: moving from ")
                        .and_then(|s| s.split_once(" to "))
                        .map(|(from, _)| from)
                })
                .ok_or_else(|| {
                    invalid(format!(
                        "no previous branch recorded in place `{}`",
                        path.display()
                    ))
                })?;
            if resolve_ref_commit(r, &local_branch_ref(from))?.is_some() {
                return Ok(from.into());
            }
            Err(invalid(
                if from.len() >= 40 && from.bytes().all(|b| b.is_ascii_hexdigit()) {
                    format!(
                        "previous checkout in place `{}` was detached HEAD `{from}`, not a local branch",
                        path.display()
                    )
                } else {
                    format!(
                        "previous branch `{from}` in place `{}` no longer exists",
                        path.display()
                    )
                },
            ))
        }
        _ => {
            validate_branch_name(&o.target)?;
            if !crate::is_valid_literal_branch_name(&o.target) {
                return Err(invalid("expected a literal local branch"));
            }
            Ok(o.target.clone())
        }
    }
}
fn plan(cwd: &Path, env: &WtEnv, o: &InPlaceSwitchOptions) -> WtResult<Plan> {
    let repo = RepoContext::discover(cwd)?;
    let doc = overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
    let path = match &o.in_place {
        None => repo
            .worktree_root
            .clone()
            .ok_or_else(|| invalid("--here requires a checked-out worktree"))?,
        Some(sel) => {
            let hits: Vec<_> = doc
                .places
                .values()
                .filter(|p| {
                    p.id == *sel
                        || p.label == *sel
                        || p.display_coordinate() == *sel
                        || p.attachment.attached_branch() == Some(sel.as_str())
                        || Path::new(&p.path) == canonicalize_with_parents(&cwd.join(sel))
                })
                .collect();
            if hits.len() > 1 {
                return Err(invalid(
                    "ambiguous place selector; use path:<absolute-path>",
                ));
            }
            match hits.first() {
                Some(p) => PathBuf::from(&p.path),
                None => crate::resolve_worktree_selector(&repo, cwd, Some(sel))?.path,
            }
        }
    };
    let place = doc
        .places
        .values()
        .find(|p| Path::new(&p.path) == path)
        .cloned()
        .ok_or_else(|| invalid("missing place"))?;
    let default = repo.default_branch_with_offline(true)?.branch;
    let target = resolve_target(&repo, &path, o, &default)?;
    let mut offline = env.clone();
    offline.offline = true;
    let cfg = ResolvedConfig::load(&repo, Some(&path), &offline, &CliConfigOverrides::default())?;
    let slots = crate::SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride)
        .list_unlocked()?
        .into_iter()
        .map(|r| (r.path, r.slot))
        .collect();
    let slot = crate::resolve_effective_port_slot(&repo, &slots, &path);
    let cd = super::compute_cd_path(env, cwd, repo.worktree_root.as_deref(), &path, o.no_cd);
    Ok(Plan {
        repo,
        doc,
        place,
        path,
        target,
        cfg,
        slot,
        cd,
        default,
    })
}
fn admission(p: &Plan) -> WtResult<PendingAdmission> {
    check_pending_admission_readonly(
        &p.repo.git_common_dir,
        PendingCaller::SwitchInPlace {
            place_path: &p.path,
            target_branch: &p.target,
        },
    )
}
fn preflight(p: &Plan, o: &InPlaceSwitchOptions) -> WtResult<(String, String)> {
    let r = &p.repo;
    let old = r.git_checked(&p.path, &["rev-parse", "--verify", "HEAD"])?;
    if r.list_worktrees()?
        .iter()
        .any(|w| !w.is_prunable && w.path != p.path && w.branch.as_deref() == Some(&p.target))
    {
        return Err(gate(
            &p.path,
            "branch-already-open",
            "branch is open in another place; jump there, swap, or vacate it first",
        ));
    }
    let target = resolve_ref_commit(r, &local_branch_ref(&p.target))?;
    if o.create == target.is_some() {
        return Err(invalid(if o.create {
            "branch already exists"
        } else {
            "branch does not exist"
        }));
    }
    let dest = if o.create {
        let b = o
            .base
            .as_deref()
            .map(|b| if b == "^" { p.default.as_str() } else { b })
            .unwrap_or("HEAD");
        validate_branch_name(b)?;
        r.git_checked(
            &p.path,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{b}^{{commit}}"),
            ],
        )?
    } else {
        target.ok_or_else(|| invalid("missing destination"))?
    };
    if attached(r, &p.path)?.is_none() {
        if !dirty_files_porcelain_z(r, &p.path)?.is_empty() {
            return Err(gate(
                &p.path,
                "detached-head-unreferenced",
                "save detached work on a branch before switching",
            ));
        }
        let refs = r.git_checked(
            &r.git_common_dir,
            &[
                "for-each-ref",
                "--format=%(refname)",
                &format!("--contains={old}"),
            ],
        )?;
        if refs.is_empty() && !(o.create && dest == old) {
            return Err(gate(
                &p.path,
                "detached-head-unreferenced",
                "give detached commits a branch or backup ref before switching",
            ));
        }
    }
    preflight_no_ignored_tree_clobber(r, &p.path, &old, &dest)?;
    Ok((old, dest))
}
fn warning(p: &Plan, names: &[String], previous: Option<&str>, dry: bool) -> String {
    let slot = p
        .slot
        .map(|s| format!("slot {s}"))
        .unwrap_or_else(|| "unassigned slot".into());
    let command = match p.place.id.as_str() {
        "" => crate::ops_inspect::quote_arg_str(&format!("path:{}", p.path.display())),
        id => crate::ops_inspect::quote_arg_str(id),
    };
    format!(
        "resources of {slot} ({}) in place `{}` {} in `{}` state (in-place switch {} resource up/down)\n  recreate with: vwt resources recreate {command}",
        names.join(", "),
        p.place.label,
        if dry { "remain" } else { "remained" },
        previous.unwrap_or("HEAD"),
        if dry { "does not run" } else { "did not run" }
    )
}
/// Preview fresh or pending recovery without provisioning any repository state.
/// ```
/// let _ = vibe_wt::preview_switch_in_place;
/// ```
pub fn preview_switch_in_place(
    cwd: &Path,
    env: &WtEnv,
    o: &InPlaceSwitchOptions,
) -> WtResult<InPlaceSwitchDryRunReport> {
    preview(|| {
        let p = plan(cwd, env, o)?;
        crate::lease::ensure_unleased_or_owned_readonly(
            &p.repo.git_common_dir,
            &p.path,
            env,
            "wait for the active agent to finish",
        )?;
        let a = admission(&p)?;
        let previous = attached(&p.repo, &p.path)?;
        let (source, target) = match a {
            PendingAdmission::ResumeSwitchInPlace(m) => (
                m.from_dest.branch_name().map(str::to_owned),
                m.target_shelf_to_restore,
            ),
            PendingAdmission::Fresh => {
                if o.create || previous.as_deref() != Some(&p.target) {
                    preflight(&p, o)?;
                }
                (
                    previous,
                    p.doc
                        .branches
                        .get(&local_branch_ref(&p.target))
                        .and_then(|b| b.shelf_id.clone()),
                )
            }
            _ => return Err(invalid("unexpected branch recovery")),
        };
        let names = p
            .cfg
            .resources
            .iter()
            .map(|r| r.name.clone())
            .collect::<Vec<_>>();
        let warning = (!names.is_empty()).then(|| warning(&p, &names, source.as_deref(), true));
        Ok(InPlaceSwitchDryRunReport {
            in_place: true,
            place_id: p.place.id,
            place_label: p.place.label,
            would_shelve_current: !dirty_files_porcelain_z(&p.repo, &p.path)?.is_empty(),
            target_path: p.path,
            cd_path: p.cd,
            previous_branch: source,
            branch: p.target,
            would_create_branch: o.create,
            would_unshelve_target_shelf_id: target,
            slot: p.slot,
            resource_state_warning: warning,
            would_execute: o.execute.clone(),
            dry_run: true,
        })
    })
}
fn marker(p: &Plan, o: &InPlaceSwitchOptions) -> WtResult<PendingInPlaceMarker> {
    let (old, dest) = preflight(p, o)?;
    let from = attached(&p.repo, &p.path)?;
    let before_old = from
        .as_deref()
        .and_then(|b| p.doc.branches.get(&local_branch_ref(b)))
        .cloned();
    let before_new = p.doc.branches.get(&local_branch_ref(&p.target)).cloned();
    let parent = o
        .base
        .as_deref()
        .and_then(|b| crate::ops_branch::resolve_known_branch_key(&p.doc, b).ok())
        .or_else(|| from.as_deref().map(local_branch_ref));
    let op_id = next_op_id();
    Ok(PendingInPlaceMarker {
        idempotency_key: format!("in-place:{op_id}"),
        planned_source_shelf_id: format!("shelf-{op_id}-src"),
        op_id,
        kind: PendingInPlaceKind::Forward,
        phase: PendingInPlacePhase::ShelvingSource,
        place_id: p.place.id.clone(),
        worktree_path: p.path.clone(),
        from_dest: from.map_or(
            PendingCheckoutTarget::Detached { oid: old.clone() },
            |name| PendingCheckoutTarget::Branch {
                name,
                target_oid: old,
                create: false,
                created_parent_ref: None,
            },
        ),
        to_dest: PendingCheckoutTarget::Branch {
            name: p.target.clone(),
            target_oid: dest,
            create: o.create,
            created_parent_ref: parent,
        },
        rollback_place_attachment: p.place.attachment.clone(),
        rollback_place_head_cursor: p.place.head_cursor.clone(),
        rollback_from_branch_record: before_old.clone(),
        rollback_to_branch_record: before_new.clone(),
        historical_before_old_record: before_old,
        historical_before_new_record: before_new.clone(),
        source_shelf_outcome: SourceShelfOutcome::Pending,
        target_shelf_to_restore: before_new.and_then(|b| b.shelf_id),
        target_shelf_applied: false,
        delete_created_branch_on_undo: None,
        backup_ref: None,
        rollback_reason: None,
    })
}
fn deliver(
    p: Plan,
    env: &WtEnv,
    o: &InPlaceSwitchOptions,
    m: Option<&PendingInPlaceMarker>,
    restored: usize,
    hooks: Option<&crate::ApprovedHookPlan>,
) -> WtResult<InPlaceSwitchReport> {
    let previous = m
        .and_then(|m| m.from_dest.branch_name().map(str::to_owned))
        .or_else(|| p.place.attachment.attached_branch().map(str::to_owned));
    let created = m.is_some_and(|m| m.to_dest.created_branch_full_ref().is_some());
    let mut resource_warning = None;
    if m.is_some() && !p.cfg.resources.is_empty() {
        let status = crate::hooks::resources::run_resources_status(
            &p.path,
            env,
            Some(&format!("path:{}", p.path.display())),
        )?;
        let names: Vec<_> = status
            .declared
            .iter()
            .filter(|d| {
                matches!(
                    d.state,
                    crate::hooks::resources::ResourceHealthState::Up
                        | crate::hooks::resources::ResourceHealthState::Unchecked
                )
            })
            .map(|d| d.name.clone())
            .chain(status.unreleased.iter().map(|d| d.name.clone()))
            .collect();
        if !names.is_empty() {
            resource_warning = Some(warning(&p, &names, previous.as_deref(), false));
        }
    }
    if let Some(h) = hooks {
        let ctx = resources::context(&p.repo, &p.cfg, &p.path, &p.target, &p.default, p.slot);
        crate::hooks::with_switch_reason(
            Some(if created {
                "in-place-create"
            } else {
                "in-place"
            }),
            || h.run_phase(HookPhase::PostSwitch, &ctx),
        )?;
    }
    if let (Some(file), Some(cd)) = (env.directive_cd_file.as_deref(), p.cd.as_deref()) {
        write_cd_directive(file, cd)?;
    }
    let code = if o.execute.is_empty() {
        None
    } else {
        let code = super::spawn_execute_command(
            &o.execute,
            &p.path,
            p.slot,
            p.slot.map(|s| s.saturating_mul(p.cfg.port_stride.into())),
        )?;
        if let Some(file) = env.directive_cd_file.as_deref() {
            withdraw_missing_cd_target(file)?;
        }
        Some(code)
    };
    let mut place = p.place;
    place.attachment = PlaceAttachment::Attached {
        branch: p.target.clone(),
    };
    Ok(InPlaceSwitchReport {
        in_place: true,
        noop: m.is_none(),
        display_coordinate: place.display_coordinate(),
        place_id: place.id,
        place_label: place.label,
        target_path: p.path,
        cd_path: p.cd,
        previous_branch: previous,
        branch: p.target,
        branch_created: created,
        shelved_previous_shelf_id: m.and_then(|m| m.captured_source_shelf_id()),
        unshelved_paths: restored,
        slot: p.slot,
        resource_state_warning: resource_warning,
        executed_exit_code: code,
        undo_id: m.map(|m| m.op_id.clone()),
    })
}
/// Execute or resume a serialized switch, releasing all locks before post-actions.
/// ```
/// let _ = vibe_wt::run_switch_in_place;
/// ```
pub fn run_switch_in_place(
    cwd: &Path,
    env: &WtEnv,
    o: &InPlaceSwitchOptions,
) -> WtResult<InPlaceSwitchReport> {
    let mut p = preview(|| plan(cwd, env, o))?;
    let pre = admission(&p)?;
    let lease = crate::lease::acquire_owner_serialized_lease_guard(
        &p.repo.git_common_dir,
        &p.path,
        env,
        crate::lease::OWNER_SYNC_WAIT,
        "wait for the active agent to finish",
    )?;
    if matches!(pre, PendingAdmission::Fresh)
        && !o.create
        && preview(|| attached(&p.repo, &p.path))?.as_deref() == Some(&p.target)
    {
        let lock = acquire_journal_lock(&p.repo.git_common_dir)?;
        let a = admission(&p)?;
        if matches!(a, PendingAdmission::Fresh)
            && preview(|| attached(&p.repo, &p.path))?.as_deref() == Some(&p.target)
        {
            drop(lock);
            drop(lease);
            return deliver(p, env, o, None, 0, None);
        }
    }
    let hooks = HookPlan::collect(
        &p.repo,
        Some(&p.path),
        env,
        &CliConfigOverrides::default(),
        &[HookPhase::PreSwitch, HookPhase::PostSwitch],
    )?
    .approve(&load_approvals(env)?, o.yes, o.is_tty)?;
    if matches!(pre, PendingAdmission::Fresh) {
        preview(|| preflight(&p, o))?;
        let ctx = resources::context(
            &p.repo,
            &p.cfg,
            &p.path,
            p.place.attachment.attached_branch().unwrap_or("HEAD"),
            &p.target,
            p.slot,
        );
        crate::hooks::with_switch_reason(
            Some(if o.create {
                "in-place-create"
            } else {
                "in-place"
            }),
            || hooks.run_phase(HookPhase::PreSwitch, &ctx),
        )?;
    }
    let lock = acquire_journal_lock(&p.repo.git_common_dir)?;
    let a = admission(&p)?;
    ensure_initialized(&p.repo.git_common_dir)?;
    let store = FamilyStore::new(&p.repo.git_common_dir);
    let mut m = match a {
        PendingAdmission::ResumeSwitchInPlace(m) => *m,
        PendingAdmission::Fresh => {
            p.doc = preview(|| overlay_live_inventory(&store))?;
            p.place = p
                .doc
                .places
                .get(&p.place.id)
                .cloned()
                .ok_or_else(|| invalid("place disappeared"))?;
            let m = preview(|| marker(&p, o))?;
            write_pending_in_place(&p.repo.git_common_dir, &m)?;
            m
        }
        _ => return Err(invalid("unexpected branch recovery")),
    };
    let restored = drive_pending_in_place_state_machine(
        &p.repo,
        &store,
        &crate::ShelfStore::new(&p.repo.git_common_dir),
        &lock,
        &mut m,
    )?;
    drop(lock);
    drop(lease);
    deliver(p, env, o, Some(&m), restored, Some(&hooks))
}

#![deny(unsafe_code)]
use super::{RemoveOptions, unmerged::resolve_slot_for_hooks};
use crate::{
    WtEnv, WtError, WtResult,
    config::{CliConfigOverrides, ResolvedConfig},
    family::{self, remove_plan::Plan},
    git::{RepoContext, WorktreeInfo},
    hooks::{HookContext, resources::*},
    ops_switch::resources,
};
use std::path::{Path, PathBuf};
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "resources".into(),
        reason: reason.into(),
    }
}
pub(crate) fn approve_down(
    repo: &RepoContext,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    ctx: &HookContext,
    yes: bool,
    tty: bool,
) -> WtResult<ApprovedResourcePlan> {
    preview_resources(
        &cfg.resources,
        ctx,
        Some(&repo.git_common_dir.to_string_lossy()),
        true,
    )?;
    collect_approved_resources(
        repo,
        &cfg.resources,
        &super::load_approvals(env)?,
        yes,
        tty,
        false,
        true,
    )
}
fn config(repo: &RepoContext, env: &WtEnv, path: &Path) -> WtResult<ResolvedConfig> {
    ResolvedConfig::load(repo, Some(path), env, &CliConfigOverrides::default())
}
fn down(
    repo: &RepoContext,
    env: &WtEnv,
    opts: &RemoveOptions,
    path: &Path,
    branch: Option<&str>,
    target: &str,
) -> WtResult<ApprovedResourcePlan> {
    let cfg = config(repo, env, path)?;
    let slot = resolve_slot_for_hooks(repo, &cfg, path)?.0;
    let ctx = resources::context(repo, &cfg, path, branch.unwrap_or("detached"), target, slot);
    approve_down(repo, env, &cfg, &ctx, opts.yes, opts.is_tty)
}
pub(crate) fn combine_obstacles(
    repo: &RepoContext,
    env: &WtEnv,
    opts: &RemoveOptions,
    store: &family::FamilyStore,
    wt: &WorktreeInfo,
    e: WtError,
) -> WtError {
    let Ok(doc) = family::overlay_live_inventory(store) else {
        return e;
    };
    let Ok(root) = family::merge_target::at_path(&doc, &wt.path) else {
        return e;
    };
    let mut stack = vec![root];
    let mut failures = vec![];
    while let Some(n) = stack.pop() {
        stack.extend(family::render::children(&doc, Some(&n.id)));
        if let Err(err) = down(repo, env, opts, Path::new(&n.path), n.branch.as_deref(), "") {
            failures.push(format!("{}: {err}", n.path));
        }
    }
    if failures.is_empty() {
        e
    } else {
        invalid(format!("{e}\n  - {}", failures.join("\n  - ")))
    }
}
pub(crate) fn collect_subtree_resource_plans(
    repo: &RepoContext,
    env: &WtEnv,
    opts: &RemoveOptions,
    plan: &Plan,
) -> WtResult<Vec<ApprovedResourcePlan>> {
    let mut plans = vec![];
    let mut failures = vec![];
    for i in &plan.items {
        match down(
            repo,
            env,
            opts,
            &i.wt.path,
            i.wt.branch.as_deref(),
            &i.effective_target,
        ) {
            Ok(p) => plans.push(p),
            Err(e) if opts.recursive => failures.push(format!("{}: {e}", i.wt.path.display())),
            Err(e) => return Err(e),
        }
    }
    if !failures.is_empty() {
        return Err(invalid(format!(
            "recursive preflight blocked:\n  - {}",
            failures.join("\n  - ")
        )));
    }
    Ok(plans)
}
pub(crate) fn validate_plans(
    repo: &RepoContext,
    env: &WtEnv,
    plan: &Plan,
    plans: &[ApprovedResourcePlan],
) -> WtResult<Vec<ResolvedConfig>> {
    if plans.len() != plan.items.len() {
        return Err(invalid("resource plan length changed"));
    }
    plan.items
        .iter()
        .zip(plans)
        .map(|(i, p)| {
            let cfg = config(repo, env, &i.wt.path)?;
            if cfg.resources != p.specs {
                return Err(invalid("resource declarations changed during preflight"));
            }
            Ok(cfg)
        })
        .collect()
}
pub(super) fn run_remove_resource_down(
    repo: &RepoContext,
    plan: Option<&ApprovedResourcePlan>,
    ctx: &HookContext,
) -> WtResult<()> {
    if let Some(p) = plan {
        let outcome = p.run_down_recording_failures(&repo.git_common_dir, ctx, true)?;
        for r in outcome.unreleased {
            eprintln!("Resource {} unreleased; run vwt resources status", r.name);
        }
    }
    Ok(())
}
pub(super) fn clear_removed_worktree_lifecycle(common: &Path, path: &Path) -> WtResult<()> {
    crate::lifetime::remove_worktree_lifetime(common, path)?;
    crate::ops_sleep::clear_sleep_record(common, path)?;
    Ok(())
}

use super::{PruneOptions, PruneSkipped};
use crate::lifetime::{self, LifetimeEvalStatus as Eval, LifetimePolicy as Policy};
pub(super) fn evaluate(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &WorktreeInfo,
    target: &str,
    time: u64,
) -> WtResult<Option<Eval>> {
    if lifetime::get_worktree_lifetime_readonly(&repo.git_common_dir, &wt.path)?.is_none() {
        return Ok(None);
    }
    lifetime::evaluate_worktree_lifetime(repo, env, wt, target, time).map(Some)
}
pub(super) fn eligible(e: &Option<Eval>) -> bool {
    matches!(
        e,
        None | Some(
            Eval::Expired { .. }
                | Eval::Active {
                    policy: Policy::Merged,
                    ..
                }
        )
    )
}
pub(super) fn age_applies(e: &Option<Eval>) -> bool {
    matches!(
        e,
        None | Some(
            Eval::Expired {
                policy: Policy::Merged,
                ..
            } | Eval::Active {
                policy: Policy::Merged,
                ..
            }
        )
    )
}
pub(super) fn still_eligible(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &WorktreeInfo,
    id: Option<(u64, u64)>,
    target: &str,
    default: &str,
    min: u64,
) -> WtResult<bool> {
    let Some(id) = id else { return Ok(false) };
    if crate::ops_trash::dir_identity_nofollow(&wt.path).ok() != Some(id)
        || !repo
            .list_worktrees()?
            .iter()
            .any(|w| w.path == wt.path && w.branch == wt.branch && !w.is_locked)
    {
        return Ok(false);
    }
    let Some(b) = wt.branch.as_deref() else {
        return Ok(false);
    };
    let time = lifetime::now_epoch_secs();
    let eval = evaluate(repo, env, wt, target, time)?;
    Ok(cleanup_hold(env, repo, wt, target, time, min).is_none()
        && eligible(&eval)
        && (!age_applies(&eval) || worktree_age_secs(repo, &wt.path, b, time) >= min)
        && family::merge_target::omitted(repo, &wt.path, default).is_ok_and(|v| v == target)
        && crate::git::integration::check_branch_integration(repo, b, target)?
            .reason
            .is_some())
}
pub(super) fn preview_down(
    repo: &RepoContext,
    env: &WtEnv,
    path: &Path,
    branch: &str,
    target: &str,
) -> WtResult<Vec<PlannedResourceCommand>> {
    let cfg = config(repo, env, path)?;
    resources::preview(
        repo,
        &cfg,
        path,
        branch,
        target,
        resolve_slot_for_hooks(repo, &cfg, path)?.0,
        true,
    )
}
pub(super) fn skip(
    repo: &RepoContext,
    wt: &WorktreeInfo,
    eval: &Option<Eval>,
    reason: String,
    other: Option<&Path>,
) -> PruneSkipped {
    use crate::ops_inspect::quote_arg_str as q;
    let mut r = PruneSkipped {
        worktree_path: wt.path.clone(),
        branch: wt.branch.clone(),
        reason,
        expired_reason: None,
        remedy: None,
    };
    let Some(Eval::Expired { reason, .. }) = eval else {
        return r;
    };
    r.expired_reason = Some(reason.clone());
    let path = q(&wt.path.to_string_lossy());
    let sel = q(&format!("path:{}", wt.path.display()));
    let other = other.unwrap_or(&wt.path).to_string_lossy();
    r.remedy = Some(match r.reason.as_str() {
        "has living children" => format!("vwt remove {sel} --reparent"),
        "default branch" => format!("vwt -C {path} status --until manual"),
        "locked on disk" => format!(
            "git -C {} worktree unlock {path}",
            q(&repo.repo_root.to_string_lossy())
        ),
        "contains nested worktree" => format!("vwt remove {}", q(&format!("path:{other}"))),
        s if s.starts_with("younger than") => "vwt prune --min-age 0s".into(),
        s if s.starts_with("leased by") => format!("vwt status {sel}"),
        s if s.starts_with("borrowed via") => format!("vwt -C {} init --force", q(&other)),
        s if s.starts_with("not integrated") => format!("vwt remove {sel}"),
        _ => format!("vwt -C {path} status"),
    });
    r
}
pub(super) fn sleep(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    wt: &WorktreeInfo,
    opts: &PruneOptions,
    min: u64,
    time: u64,
) -> bool {
    use crate::ops_sleep::*;
    if repo.worktree_root.as_ref() == Some(&wt.path)
        || worktree_idle_age_secs(&wt.path, time).is_none_or(|a| a < min)
    {
        return false;
    }
    let target = format!("path:{}", wt.path.display());
    match run_sleep_with_min_idle(
        cwd,
        env,
        &SleepOptions {
            target: Some(target.clone()),
            dry_run: opts.dry_run,
        },
        Some((min, time)),
    ) {
        Ok(r)
            if !r.skipped_not_idle
                && !r.already_sleeping
                && (!r.evicted_dirs.is_empty() || !r.evicted_symlinks.is_empty()) =>
        {
            if !opts.dry_run {
                eprintln!(
                    "Slept {}; wake: vwt wake {}",
                    wt.path.display(),
                    crate::ops_inspect::quote_arg_str(&target)
                )
            }
            true
        }
        Err(e) => {
            eprintln!("Could not sleep {}: {e}", wt.path.display());
            false
        }
        _ => false,
    }
}
pub(crate) fn auto(cwd: &Path, env: &WtEnv, exclude: &[PathBuf]) -> WtResult<()> {
    super::prune::prune(
        cwd,
        env,
        &PruneOptions {
            yes: false,
            is_tty: false,
            ..Default::default()
        },
        None,
        exclude,
    )?;
    Ok(())
}
use std::{fs, time::UNIX_EPOCH};
pub(super) fn cleanup_hold(
    env: &WtEnv,
    repo: &RepoContext,
    wt: &WorktreeInfo,
    target: &str,
    time: u64,
    min: u64,
) -> Option<String> {
    use lifetime::cleanup::*;
    // A recorded creation time takes precedence over Git marker rewrites.
    let stored = match lifetime::get_worktree_lifetime_readonly(&repo.git_common_dir, &wt.path) {
        Ok(v) => v,
        Err(_) => return Some("cannot verify creation time".into()),
    };
    let created_ms = if min == 0 {
        0
    } else if let Some(record) = stored {
        record.created_at_epoch_secs.saturating_mul(1000)
    } else {
        fs::metadata(wt.path.join(".git"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(time * 1000, |t| t.as_millis() as u64)
    };
    let Ok(mut policy) = Policy::for_prune(env, &repo.repo_root) else {
        return Some("cleanup: invalid host policy".into());
    };
    // WorkspaceEvidence identifies a member by its common Git directory, not its checkout.
    if let Some(rule) = policy
        .repositories
        .remove(repo.repo_root.to_string_lossy().as_ref())
    {
        policy
            .repositories
            .insert(repo.git_common_dir.to_string_lossy().into_owned(), rule);
    }
    let retention = policy.global.inactive
        || policy.global.unchanged
        || policy
            .repositories
            .values()
            .any(|v| matches!(v,Override::Custom{rules} if rules.inactive || rules.unchanged));
    let c = super::prune_policy::WorkspaceEvidence {
        id: wt.path.to_string_lossy().into_owned(),
        created_ms,
        active_ms: if retention {
            time.saturating_sub(worktree_idle_age_secs(&wt.path, time).unwrap_or_default())
                .saturating_mul(1000)
        } else {
            0
        },
        repo,
        tree: wt,
        target,
        holds: Default::default(),
    };
    let Ok((pinned, dirty_buffers)) =
        super::prune_policy::runtime_holds(&repo.git_common_dir, &wt.path)
    else {
        return Some("cleanup: cannot verify workspace protections".into());
    };
    match c
        .preview_with_runtime(&policy, time * 1000, pinned, dirty_buffers)
        .0
        .decision
    {
        Ok(Action::Delete) => None,
        Ok(Action::Archive) => Some("cleanup: archive required".into()),
        Err(h) => Some(format!("cleanup: {h:?}")),
    }
}
pub(super) fn worktree_age_secs(
    repo: &RepoContext,
    wt_path: &Path,
    branch: &str,
    now_secs: u64,
) -> u64 {
    let mut newest_ts = 0u64;
    if let Ok(meta) = fs::metadata(wt_path.join(".git"))
        && let Ok(mtime) = meta.modified()
        && let Ok(dur) = mtime.duration_since(UNIX_EPOCH)
    {
        newest_ts = newest_ts.max(dur.as_secs());
    }
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    if let Ok(out) = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "log",
            "-1",
            "--format=%ct",
            "--end-of-options",
            branch,
        ],
    ) && out.success
        && let Ok(ts) = out.stdout_trimmed().parse::<u64>()
    {
        newest_ts = newest_ts.max(ts);
    }
    now_secs.saturating_sub(newest_ts)
}
pub(super) fn remove_options(opts: &PruneOptions, branch: &str) -> RemoveOptions {
    RemoveOptions {
        apply: None,
        reparent: false,
        recursive: false,
        target: Some(branch.to_owned()),
        force: false,
        force_delete: false,
        keep_branch: false,
        foreground: opts.foreground,
        no_cd: false,
        yes: opts.yes,
        is_tty: opts.is_tty,
    }
}
pub(crate) fn worktree_idle_age_secs(path: &Path, time: u64) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(
        time.saturating_sub(
            modified
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs(),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guarded_prune_and_idle_recheck_changed_eligibility() {
        use crate::{
            lease::acquire_mutation_lease_guard,
            lifetime::*,
            ops_sleep::{SleepOptions, run_sleep_with_min_idle},
        };
        let tmp = tempfile::tempdir().unwrap();
        let m = tmp.path().join("main");
        let f = tmp.path().join("topic");
        for cmd in [
            "init -qb main main",
            "-C main -c user.email=t@example.org -c user.name=T commit --allow-empty -qm initial",
            "-C main worktree add -qb topic ../topic",
        ] {
            assert!(
                std::process::Command::new("git")
                    .current_dir(tmp.path())
                    .args(cmd.split_whitespace())
                    .status()
                    .unwrap()
                    .success()
            )
        }
        let repo = RepoContext::discover(&m).unwrap();
        let c = &repo.git_common_dir;
        family::ensure_initialized(c).unwrap();
        let env = WtEnv::empty();
        let wt = crate::resolve_worktree_selector(&repo, &m, Some("topic")).unwrap();
        let id = crate::ops_trash::dir_identity_nofollow(&f).unwrap();
        let check = |id| {
            let _held = acquire_mutation_lease_guard(c, &f, "test").unwrap();
            still_eligible(&repo, &env, &wt, id, "main", "main", 0).unwrap()
        };
        record_default_on_create(c, &f, None).unwrap();
        assert!(check(Some(id)));
        assert!(!check(None));
        use crate::{metadata::Metadata, ops_remove::prune_policy::DirtyBuffer};
        let first = DirtyBuffer::new(&f).unwrap();
        let second = DirtyBuffer::new(&f).unwrap();
        assert!(!check(Some(id)));
        drop(first);
        assert!(!check(Some(id)));
        drop(second);
        assert!(check(Some(id)));
        let set_pin = |pinned| {
            update_store(c, "workspace-metadata", |rows: &mut Vec<Metadata>| {
                *rows = vec![Metadata {
                    host: "local".into(),
                    id: wt.path.to_string_lossy().into_owned(),
                    pinned,
                    ..Default::default()
                }];
                ((), true)
            })
            .unwrap()
        };
        set_pin(true);
        assert!(!check(Some(id)));
        set_pin(false);
        assert!(check(Some(id)));
        crate::ops_inspect::run_status_set_until(&m, &env, Some("topic"), "manual").unwrap();
        assert!(!check(Some(id)));
        set_worktree_lifetime(c, &f, LifetimePolicy::AgentExit, now_epoch_secs()).unwrap();
        assert!(check(Some(id)));
        mark_agent_exit_choice_recorded(c, &f).unwrap();
        assert!(!check(Some(id)));
        let r = run_sleep_with_min_idle(
            &m,
            &env,
            &SleepOptions {
                target: Some("topic".into()),
                dry_run: false,
            },
            Some((3600, now_epoch_secs())),
        )
        .unwrap();
        assert!(r.skipped_not_idle && !r.already_sleeping);
        record_default_on_create(c, &f, None).unwrap();
        fs::rename(&f, tmp.path().join("old")).unwrap();
        fs::create_dir(&f).unwrap();
        assert!(!check(Some(id)));
    }
}

#[cfg(test)]
#[path = "cleanup_prune_tests.rs"]
mod cleanup_prune_tests;

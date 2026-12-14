//! Resolve a registered worktree without mutating it or the caller’s cwd.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
pub(crate) use super::agent_switch::{admit_existing, target_dir};
use super::agent_switch::{ensure_unleased_readonly, switch};
use crate::{
    commands::agent::launch::{self, LaunchDisposition, Request},
    output::Context,
};
use anyhow::{Context as _, Result, ensure};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use vibe_wt::{WtEnv, parse_worktree_porcelain_z, run_git};
pub(crate) fn run(
    ctx: &Context,
    cwd: &Path,
    env: &WtEnv,
    yes: bool,
    offline: bool,
    args: Vec<OsString>,
) -> Result<i32> {
    let words = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .ok()
                .context("launcher arguments must be UTF-8")
        })
        .collect::<Result<Vec<_>>>()?;
    let mut env = env.clone();
    env.offline |= offline;
    launch_request(ctx, cwd, &env, yes, Request::parse(words, true)?)
}
pub(crate) fn run_picker(ctx: &Context, path: &Path, env: &WtEnv, offline: bool) -> Result<i32> {
    run(
        ctx,
        path,
        env,
        false,
        offline,
        vec!["--pick-launcher".into(), "--worktree".into(), path.into()],
    )
    .map_err(super::sanitize_wt_anyhow)
}
use launch::{
    worktree_exit::{self, WorktreeLease},
    worktree_mods::WorktreeTarget as Target,
};
use std::io::{self, IsTerminal};
use vibe_wt::{
    RepoContext,
    ops_switch::{SwitchOptions, SwitchReport, run_switch},
};

use crate::commands::{tree::tui::settings::ui_prefs::UiLaunchMode, workspace_tui::ShellMode};
fn selector_backend(explicit: Option<UiLaunchMode>, resolved: UiLaunchMode) -> Option<ShellMode> {
    match explicit.unwrap_or(resolved) {
        UiLaunchMode::Simple => None,
        UiLaunchMode::Full if explicit.is_some() => Some(ShellMode::Full),
        _ => Some(ShellMode::Zen),
    }
}

#[test]
fn wtw5_backend_precedence() {
    use UiLaunchMode::*;
    for default in [Simple, Full, Zen] {
        assert_eq!(selector_backend(Some(Simple), default), None);
        assert_eq!(selector_backend(Some(Full), default), Some(ShellMode::Full));
        assert_eq!(selector_backend(Some(Zen), default), Some(ShellMode::Zen));
        assert_eq!(
            selector_backend(None, default),
            (default != Simple).then_some(ShellMode::Zen)
        );
    }
}

pub(crate) fn launch_request(
    ctx: &Context,
    cwd: &Path,
    env: &WtEnv,
    yes: bool,
    request: Request,
) -> Result<i32> {
    launch_inner(ctx, cwd, env, yes, request).map_err(super::sanitize_wt_anyhow)
}
fn launch_inner(ctx: &Context, cwd: &Path, env: &WtEnv, yes: bool, req: Request) -> Result<i32> {
    let mut request = req;
    let interactive = worktree_exit::is_interactive_session(ctx);
    let resolved_cwd = match request.source_dir.as_deref() {
        Some(raw) => launch::resolve_explicit_dir(cwd, raw, "--source-dir")?,
        None => cwd.to_path_buf(),
    };
    let origin_cwd = cwd;
    let cwd = resolved_cwd.as_path();
    let mods = request.mods.clone();
    let agent_hint = request.name.as_deref().unwrap_or("agent");
    if request.dry_run {
        // RepoContext::discover records an audit file; preview must not even create that.
        let donor = target_dir(cwd, None)?;
        ensure!(!request.pick, "dry-run requires an explicit launcher name");
        let selected = match &mods.target {
            Target::Existing(s) => Some(target_dir(cwd, Some(s))?),
            Target::CreateAuto | Target::Picker | Target::Child { .. } => None,
            Target::CreateOrOpenNamed(s) => {
                let out = run_git(cwd, &["worktree", "list", "--porcelain", "-z"], &[], None)?;
                ensure!(out.success, "cannot list worktrees");
                parse_worktree_porcelain_z(&out.stdout)
                    .into_iter()
                    .find(|w| !w.is_prunable && w.branch.as_ref() == Some(s))
                    .map(|w| w.path)
            }
            _ => Some(donor.to_owned()),
        };
        return if let Some(target) = selected {
            let out = run_git(
                &target,
                &[
                    "--no-optional-locks",
                    "rev-parse",
                    "--path-format=absolute",
                    "--git-common-dir",
                ],
                &[],
                None,
            )?;
            ensure!(
                out.success,
                "cannot resolve Git common directory: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let common_line = std::str::from_utf8(&out.stdout)?.trim_end_matches(['\n', '\r']);
            ensure_unleased_readonly(Path::new(common_line), &target, agent_hint)?;
            let is_primary =
                worktree_exit::is_primary_worktree_readonly(Path::new(common_line), &target)?;
            admit_existing(&target, is_primary, &mods, interactive)?;
            Ok(start(ctx, origin_cwd, &target, request, None)?.code)
        } else {
            let (source, kind) = launch::resolve_source_project(
                origin_cwd,
                &donor,
                request.vibe_dir.as_deref(),
                "pending",
            )?;
            Ok(launch::launch_at(
                ctx,
                &donor,
                &source,
                kind,
                Some(&donor),
                request,
                LaunchDisposition::Wait,
                None,
            )?
            .code)
        };
    }
    let repo = RepoContext::discover(cwd)?;
    let donor = repo
        .worktree_root
        .as_deref()
        .context("launch requires a calling worktree")?;
    let mut base = repo.git_checked(cwd, &["symbolic-ref", "--short", "HEAD"])?;
    let mut oid = vibe_wt::branch_oid(&repo, &base)?;
    let target = if mods.target == Target::Picker {
        use crate::commands::{files::resolve_ui_mode, workspace_tui};
        ensure!(
            !ctx.is_unattended()
                && !ctx.is_quiet()
                && !ctx.is_json()
                && !ctx.is_plain()
                && io::stdin().is_terminal(),
            "+wtui requires an interactive terminal"
        );
        let backend = selector_backend(mods.selector_mode, resolve_ui_mode(mods.selector_mode)?);
        if let Some(mode) = backend {
            ensure!(
                io::stdout().is_terminal(),
                "+wtui requires an interactive terminal on stdout"
            );
            match workspace_tui::run_worktree_selector(
                donor.to_owned(),
                mode,
                repo.git_common_dir.clone(),
                env.offline,
            )? {
                Some(workspace_tui::SelectorChoice::Existing(path)) => {
                    Target::Existing(path.to_str().context("non-UTF8 picker path")?.into())
                }
                Some(workspace_tui::SelectorChoice::CreateAuto) => Target::CreateAuto,
                Some(workspace_tui::SelectorChoice::CreateNamed(name)) => {
                    Target::CreateOrOpenNamed(name)
                }
                None => return Ok(0),
            }
        } else {
            ensure!(
                io::stderr().is_terminal(),
                "+wtui requires an interactive terminal on stderr"
            );
            use vibe_wt::picker::{
                PickerCapabilities, PickerOutcome, run_picker_with_capabilities,
            };
            match run_picker_with_capabilities(
                cwd,
                env,
                vibe_wt::display::DisplayPolicy::Rich,
                PickerCapabilities::selector_only(),
                &|_| Default::default(),
            )? {
                PickerOutcome::Switch(path) => {
                    Target::Existing(path.to_str().context("non-UTF8 picker path")?.into())
                }
                PickerOutcome::Create(name) => Target::CreateOrOpenNamed(name),
                _ => return Ok(0),
            }
        }
    } else {
        mods.target.clone()
    };
    let mut family = None;
    let (path, root_pin, dir_created, branch_created, wanted) = match target {
        Target::CreateAuto | Target::CreateOrOpenNamed(_) => {
            let name = if let Target::CreateOrOpenNamed(s) = &target {
                if let Some(existing) = repo.list_worktrees()?.into_iter().find(|w| {
                    !w.is_bare && !w.is_prunable && w.branch.as_deref() == Some(s.as_str())
                }) {
                    ensure_unleased_readonly(&repo.git_common_dir, &existing.path, agent_hint)?;
                }
                Some(s.as_str())
            } else {
                None
            };
            let r = switch(&repo, cwd, env, yes, &base, name)?;
            let p = vibe_wt::strip_verbatim_prefix(&r.target_path);
            let root_pin = vibe_safefs::Project::open(&p)?;
            (p, root_pin, r.created, r.branch_created, r.branch)
        }
        Target::Child {
            name,
            transfer_dirty,
        } => {
            let report = run_switch(
                cwd,
                env,
                &SwitchOptions {
                    target: name.unwrap_or_default(),
                    child: true,
                    create: true,
                    no_cd: true,
                    yes,
                    no_stash: !transfer_dirty,
                    require_new_branch: true,
                    defer_family_publish: true,
                    ..Default::default()
                },
            )?;
            let op = report
                .pending_op_id
                .as_deref()
                .context("missing deferred child operation")?;
            match publish_deferred_child(&repo, donor, &report, op, || {}) {
                Ok((ids, verified_base, verified_oid, p, root_pin)) => {
                    base = verified_base;
                    oid = verified_oid;
                    family = Some(ids);
                    (
                        p,
                        root_pin,
                        report.created,
                        report.branch_created,
                        report.branch,
                    )
                }
                Err(error) => {
                    vibe_wt::mark_pending_child_partial(&repo, op).context(format!(
                        "child retained after acquisition failure: {error:#}"
                    ))?;
                    return Err(error);
                }
            }
        }
        existing => {
            let raw_p = match existing {
                Target::Existing(s) => target_dir(cwd, Some(&s))?,
                _ => donor.to_owned(),
            };
            let p = vibe_wt::strip_verbatim_prefix(&raw_p);
            let root_pin = vibe_safefs::Project::open(&p)?;
            ensure_unleased_readonly(&repo.git_common_dir, &p, agent_hint)?;
            (p, root_pin, false, false, None)
        }
    };
    let worktrees = repo.list_worktrees()?;
    let entry = worktrees
        .iter()
        .find(|w| w.path == path && !w.is_bare && !w.is_prunable)
        .context("not a registered worktree")?;
    let branch = entry
        .branch
        .clone()
        .context("detached worktree has no launch branch")?;
    ensure!(
        wanted.as_ref().is_none_or(|n| n == &branch),
        "worktree changed during acquisition"
    );
    let (child_family_id, parent_family_id, parent_parent_id) = family
        .map_or((None, None, None), |(child, parent, edge)| {
            (Some(child), Some(parent), edge)
        });
    let is_primary = worktree_exit::is_primary_worktree_entry(repo.is_bare, &repo.repo_root, &path);
    let lease = WorktreeLease {
        root_pin,
        child_family_id,
        parent_family_id,
        parent_parent_id,
        path,
        branch,
        launch_base_branch: base,
        launch_base_oid: oid,
        dir_created,
        branch_created,
        is_primary,
    };
    lease.admit(&mods, interactive)?;
    ensure_unleased_readonly(&repo.git_common_dir, &lease.path, agent_hint)?;
    if request.pick {
        let settings = crate::commands::app::global::settings_root()?;
        let config = vibe_app::AgentsConfig::load(&settings).map_err(vibe_app::AppError::from)?;
        let launchers = crate::commands::agent::launchers::resolve_all(&settings, &config)?;
        let names = launchers.iter().map(|l| &l.name).collect::<Vec<_>>();
        let Some(i) = dialoguer::Select::new()
            .with_prompt("Launch agent")
            .items(&names)
            .interact_opt()?
        else {
            return Ok(0);
        };
        request.name = Some(names[i].clone());
    }
    let active_agent_lease = vibe_wt::lease::acquire_agent_session_lease(
        &repo.git_common_dir,
        &lease.path,
        Some(&lease.branch),
        request.name.as_deref().unwrap_or("agent"),
    )?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    verify_hydrate_and_record_owned_lifetime(&repo, donor, &lease, now, || {})?;
    let terminal = worktree_exit::TerminalState::capture()?;
    let lease_owners = env.merged_lease_owners(active_agent_lease.owner_proof());
    let outcome = start(ctx, origin_cwd, &lease.path, request, Some(&lease_owners));
    let restore_res = terminal.restore();
    restore_res?;
    worktree_exit::finish(
        ctx,
        &repo,
        env,
        yes,
        &lease,
        &mods,
        outcome?,
        active_agent_lease,
    )
}

type FamilyIds = (String, String, Option<String>);
fn publish_deferred_child(
    repo: &RepoContext,
    donor: &Path,
    report: &SwitchReport,
    op: &str,
    before_hydrate_hook: impl FnOnce(),
) -> Result<(FamilyIds, String, String, PathBuf, vibe_safefs::Project)> {
    let p = vibe_wt::strip_verbatim_prefix(&report.target_path);
    let root_pin = vibe_safefs::Project::open(&p)?;
    let expected_id = root_pin.root_identity()?;
    let parent_id = report
        .parent_family_id
        .as_ref()
        .context("missing parent ID")?;
    let snapshot = vibe_wt::family::FamilyStore::new(&repo.git_common_dir).read()?;
    let parent = snapshot
        .nodes
        .get(parent_id)
        .context("parent disappeared during acquisition")?;
    let verified_base = report
        .parent_branch
        .clone()
        .context("missing verified parent branch")?;
    let verified_oid = report
        .parent_oid
        .clone()
        .context("missing verified parent OID")?;
    ensure!(
        parent.branch.as_ref() == Some(&verified_base),
        "parent branch changed during acquisition"
    );
    before_hydrate_hook();
    ensure!(
        vibe_safefs::Project::open(&p)?.root_identity()? == expected_id,
        "worktree directory identity changed before child hydration"
    );
    super::hydrate::hydrate_protected(Some(donor), &p, None, &report.protected_paths)?;
    ensure!(
        vibe_safefs::Project::open(&p)?.root_identity()? == expected_id,
        "worktree directory identity changed during child hydration"
    );
    let node = vibe_wt::finalize_pending_child(
        repo,
        op,
        report.transfer_mode.context("missing transfer mode")?,
    )?;
    Ok((
        (node.id, parent_id.clone(), parent.parent_id.clone()),
        verified_base,
        verified_oid,
        p,
        root_pin,
    ))
}
fn verify_hydrate_and_record_owned_lifetime(
    repo: &RepoContext,
    donor: &Path,
    lease: &WorktreeLease,
    now_secs: u64,
    after_hydrate_hook: impl FnOnce(),
) -> Result<()> {
    use vibe_wt::lifetime::{LifetimePolicy, set_worktree_lifetime};
    lease.verify(repo)?;
    if lease.dir_created && lease.child_family_id.is_none() {
        super::hydrate::hydrate(Some(donor), &lease.path, None)?;
    }
    after_hydrate_hook();
    lease.verify(repo)?;
    if lease.owned() {
        set_worktree_lifetime(
            &repo.git_common_dir,
            &lease.path,
            LifetimePolicy::AgentExit,
            now_secs,
        )?;
    }
    Ok(())
}
fn start(
    ctx: &Context,
    origin_cwd: &Path,
    target: &Path,
    request: Request,
    lease_owners: Option<&str>,
) -> Result<launch::ChildOutcome> {
    let (source, kind) =
        launch::resolve_source_project(origin_cwd, target, request.vibe_dir.as_deref(), "none")?;
    launch::launch_at(
        ctx,
        target,
        &source,
        kind,
        None,
        request,
        LaunchDisposition::Wait,
        lease_owners,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use vibe_wt::lifetime::{LifetimePolicy::Merged, get_worktree_lifetime_readonly};
    #[test]
    fn pre_and_post_hydration_child_protected_hydration_and_parent_oid_propagation() -> Result<()> {
        for case in ["before", "after", "child", "advanced"] {
            let tmp = tempfile::tempdir()?;
            let donor = tmp.path().canonicalize()?.join("repo");
            fs::create_dir(&donor)?;
            let git = |args: &[&str]| -> Result<()> {
                ensure!(run_git(&donor, args, &[], None)?.success, "git {args:?}");
                Ok(())
            };
            git(&["init", "-qb", "main"])?;
            git(&["config", "user.name", "T"])?;
            git(&["config", "user.email", "t@e.st"])?;
            git(&["commit", "--allow-empty", "-qm", "base"])?;
            let repo = RepoContext::discover(&donor)?;
            let common = &repo.git_common_dir;
            let sampled = vibe_wt::branch_oid(&repo, "main")?;
            git(&["commit", "--allow-empty", "-qm", "advance"])?;
            let child = matches!(case, "child" | "advanced");
            let opts = SwitchOptions {
                target: case.into(),
                child,
                create: true,
                no_cd: true,
                no_stash: child,
                defer_family_publish: child,
                ..Default::default()
            };
            let r = run_switch(&donor, &WtEnv::empty(), &opts)?;
            let p = vibe_wt::strip_verbatim_prefix(&r.target_path);
            let policy = || get_worktree_lifetime_readonly(common, &p).map(|r| r.unwrap().policy);
            let replace = || {
                let old = tmp.path().join("old");
                fs::rename(&p, &old).unwrap();
                fs::create_dir(&p).unwrap();
                fs::copy(old.join(".git"), p.join(".git")).unwrap();
            };
            let (base, oid, root_pin) = if let Some(op) = &r.pending_op_id {
                let result = publish_deferred_child(&repo, &donor, &r, op, || {
                    if case == "child" {
                        replace()
                    }
                });
                if case == "child" {
                    assert!(
                        result
                            .err()
                            .unwrap()
                            .to_string()
                            .contains("before child hydration")
                    );
                    vibe_wt::mark_pending_child_partial(&repo, op)?;
                    let doc = vibe_wt::family::FamilyStore::new(common).read()?;
                    assert_eq!(
                        doc.pending[op].phase,
                        vibe_wt::family::PendingPhase::Partial
                    );
                    assert_eq!(fs::read_dir(&p)?.count(), 1);
                    assert_eq!(policy()?, Merged);
                    continue;
                }
                let (_, base, oid, _, pin) = result?;
                (base, oid, pin)
            } else {
                (
                    "main".into(),
                    sampled.clone(),
                    vibe_safefs::Project::open(&p)?,
                )
            };
            let lease = WorktreeLease {
                path: p.clone(),
                root_pin,
                branch: case.into(),
                launch_base_branch: base,
                launch_base_oid: oid,
                dir_created: true,
                branch_created: true,
                is_primary: false,
                child_family_id: None,
                parent_family_id: None,
                parent_parent_id: None,
            };
            if child {
                assert_eq!(Some(lease.launch_base_oid.clone()), r.parent_oid);
                assert_ne!(lease.launch_base_oid, sampled);
                assert_eq!(Some(lease.launch_base_branch), r.parent_branch);
                continue;
            }
            let _guard =
                vibe_wt::lease::acquire_agent_session_lease(common, &p, Some(case), "probe")?;
            if case == "before" {
                replace();
            }
            let error = verify_hydrate_and_record_owned_lifetime(&repo, &donor, &lease, 1, || {
                assert_eq!(case, "after");
                replace();
            })
            .unwrap_err();
            assert!(error.to_string().contains("directory identity changed"));
            assert_eq!(fs::read_dir(&p)?.count(), 1);
            assert_eq!(policy()?, Merged);
        }
        Ok(())
    }
}

#![deny(unsafe_code)]
//! Resolution of ordinary (non-family) switch destinations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
pub(super) fn resolve_or_create_target(
    env: &WtEnv,
    repo: &RepoContext,
    cwd: &Path,
    cfg: &ResolvedConfig,
    worktrees: &[WorktreeInfo],
    default_branch: &str,
    raw_target: &str,
    opts: &SwitchOptions,
    pinned: Option<&str>,
) -> WtResult<SwitchResolution> {
    if raw_target == "@" {
        let cur = repo
            .worktree_root
            .clone()
            .ok_or_else(|| WtError::WorktreeNotFound {
                query: "@".to_owned(),
            })?;
        let branch = worktrees
            .iter()
            .find(|w| w.path == cur)
            .and_then(|w| w.branch.clone());
        return Ok(SwitchResolution {
            target_path: cur,
            branch,
            created: false,
            branch_created: false,
            clobbered_backup: None,
        });
    }

    if raw_target == "-" {
        let prev = read_previous_worktree(&repo.git_common_dir, repo.worktree_root.as_deref())?;
        let branch = worktrees
            .iter()
            .find(|w| w.path == prev)
            .and_then(|w| w.branch.clone());
        return Ok(SwitchResolution {
            target_path: prev,
            branch,
            created: false,
            branch_created: false,
            clobbered_backup: None,
        });
    }

    let create = opts.create || opts.require_new_branch;
    let (resolved_name, existing) =
        crate::selector::switch_target(repo, cwd, worktrees, raw_target, default_branch, create)?;
    if let Some(w) = existing {
        return Ok(SwitchResolution {
            target_path: w.path,
            branch: w.branch,
            created: false,
            branch_created: false,
            clobbered_backup: None,
        });
    }
    validate_branch_name(&resolved_name)?;
    let local_branch_exists = branch_exists(repo, &resolved_name)?;
    if opts.require_new_branch && local_branch_exists {
        return Err(WtError::InvalidBranchName {
            name: resolved_name,
            reason: "branch already exists; a fresh branch is required".into(),
        });
    }
    if !create && !local_branch_exists {
        return Err(WtError::WorktreeNotFound {
            query: resolved_name,
        });
    }

    let dest = compute_destination_path(repo, cwd, cfg, &resolved_name, opts)?;
    crate::ops_switch::history::validate_candidate_worktree_path_for_branch(
        repo,
        worktrees,
        &dest,
        Some(&resolved_name),
    )?;

    let prefs = crate::forge::preferences::GitPreferences::host(env)?;
    let settings = crate::repo_settings::Settings::for_checkout(env, &repo.repo_root)?;
    let shares = settings.shared_paths(&repo.repo_root, &dest, true)?;
    let clobbered_backup = if fs::symlink_metadata(&dest).is_ok() {
        if !opts.clobber {
            return Err(WtError::PathOverlap {
                candidate: dest.clone(),
                existing: dest,
            });
        }
        Some(atomic_clobber_backup(&dest)?)
    } else {
        None
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
    }

    let create_flag = create && !local_branch_exists;
    let base_ref = if create_flag {
        pinned.or(opts.base.as_deref())
    } else {
        None
    };
    // The target has already been selected (and may already include a user prefix).
    let mut plan = prefs
        .create(
            &dest,
            "",
            &resolved_name,
            base_ref.unwrap_or("HEAD"),
            cfg!(windows),
        )
        .map_err(|_| WtError::InvalidBranchName {
            name: resolved_name.clone(),
            reason: "invalid worktree branch or base".into(),
        })?;
    if !create_flag {
        plan.argv = worktree_add_args(&dest, &resolved_name, None, false)?;
    }
    dispatch_add(repo, &plan)?;
    crate::recipe::task::install_shares(&repo.repo_root, &dest, shares)?;

    Ok(SwitchResolution {
        target_path: canonicalize_with_parents(&dest),
        branch: Some(resolved_name),
        created: true,
        branch_created: create_flag,
        clobbered_backup,
    })
}

impl SwitchOptions {
    /// Resolve a CLI target without weakening the domain's required branch/path.
    ///
    /// ```
    /// use vibe_wt::SwitchOptions;
    /// assert_eq!(SwitchOptions::require_target(Some("main".into()))?, "main");
    /// assert!(SwitchOptions::require_target(None).is_err());
    /// # Ok::<(), vibe_wt::WtError>(())
    /// ```
    pub fn require_target(target: Option<String>) -> WtResult<String> {
        target.ok_or(WtError::FeatureUnavailable {
            feature: if cfg!(feature = "tui") {
                "interactive terminal"
            } else {
                "tui"
            },
            action: "switch without a target",
            hint: "use vwt list --json and vwt switch <branch>",
        })
    }
}

pub(super) fn attached(r: &RepoContext, path: &Path) -> WtResult<Option<String>> {
    let out = r.git(path, &["symbolic-ref", "-q", "--short", "HEAD"])?;
    match out.status_code {
        Some(0) => Ok(Some(out.stdout_trimmed())),
        Some(1) => Ok(None),
        code => Err(WtError::Git {
            args: "symbolic-ref -q HEAD".into(),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            code,
        }),
    }
}

fn dispatch_add(repo: &RepoContext, plan: &crate::forge::preferences::CreatePlan) -> WtResult<()> {
    static QUEUE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let execute = |args: &[String], timeout| {
        let refs = args.iter().map(String::as_str).collect::<Vec<_>>();
        let out = crate::git::run_git_with_timeout(
            &repo.git_common_dir,
            &refs,
            timeout,
            &[],
            Some(&repo.audit),
        )?;
        if !out.success {
            return Err(WtError::Git {
                args: args.join(" "),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                code: out.status_code,
            });
        }
        Ok(())
    };
    plan.dispatch_checked(
        |args, t| {
            let _guard = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            execute(args, t)
        },
        execute,
        |args| {
            let dir = repo.git_common_dir.clone();
            let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            let _ = std::thread::Builder::new()
                .name("ref-maintenance".into())
                .spawn(move || {
                    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
                    let _ = crate::git::run_git_with_timeout(
                        &dir,
                        &args,
                        std::time::Duration::from_secs(60),
                        &[],
                        Some(&crate::git::audit::CommandAuditLog::new(&dir)),
                    );
                });
        },
    )
}

use crate::repo_settings::Settings;
// Report eligibility for a prompt, not authorization to modify agent files.
// A checkout may veto host policy but cannot opt itself in. Fail closed on
// unreadable policy without turning an ordinary switch into a launch failure.
pub(super) fn request_trust(env: &WtEnv, destination: &Path) -> bool {
    fn agents(file: &Path) -> Option<toml::Table> {
        let raw = crate::recipe::storage::read(file, 4 * 1024 * 1024)
            .ok()?
            .unwrap_or_default();
        let mut doc: toml::Table = toml::from_str(&raw).ok()?;
        match doc.remove("agents") {
            None => Some(Default::default()),
            Some(toml::Value::Table(t)) => Some(t),
            _ => None,
        }
    }
    let Some(host) = env
        .vibe_settings
        .as_ref()
        .and_then(|dir| agents(&dir.join("settings.toml")))
    else {
        return false;
    };
    let enabled = host
        .get("workspace_trust")
        .is_none_or(|v| v.as_str() == Some("ask") || v.as_bool() == Some(true));
    let Ok(settings) = Settings::for_checkout(env, destination) else {
        return false;
    };
    let inherited = std::env::var("VIBE_AGENT_WORKSPACE_TRUST").as_deref() == Ok("pre-trust");
    let allowed = [".vibe", ".vibevm"].iter().all(|dir| {
        let Some(local) = agents(&destination.join(dir).join("settings.local.toml")) else {
            return false;
        };
        local.get("repo").is_none_or(|repo| {
            repo.as_table().is_some_and(|table| {
                table
                    .get("agent_workspace_trust")
                    .is_none_or(|v| v.as_str() == Some("pre-trust"))
            })
        })
    });
    settings
        .launch(false, enabled, inherited, allowed)
        .request_trust
}

pub(super) fn wait(settings: &Settings, opts: &SwitchOptions) -> bool {
    !opts.execute.is_empty() && !settings.launch(true, false, false, false).ready
}
pub(super) fn execute_argv(settings: &Settings, args: &[String]) -> WtResult<Vec<String>> {
    if !cfg!(windows) || args.is_empty() {
        return Ok(args.to_vec());
    }
    let mut command = settings.windows_command(
        None,
        matches!(args[0].as_str(), "git" | "git.exe"),
        &args[0],
    )?;
    command.extend_from_slice(&args[1..]);
    Ok(command)
}
pub(super) fn project(
    cwd: &Path,
    env: &WtEnv,
    opts: &SwitchOptions,
    branch: &str,
) -> WtResult<SwitchReport> {
    validate_branch_name(branch)?;
    if opts.child
        || opts.clobber
        || opts.base.is_some()
        || opts.until.is_some()
        || !opts.execute.is_empty()
        || opts.require_new_branch
        || opts.link_mode.is_some()
    {
        return Err(crate::recipe::invalid("unsupported project switch options"));
    }
    let repo = RepoContext::discover(cwd)?;
    let cfg = ResolvedConfig::load(
        &repo,
        repo.worktree_root.as_deref(),
        env,
        &Default::default(),
    )?;
    let dest = compute_destination_path(&repo, cwd, &cfg, branch, opts)?;
    history::validate_candidate_worktree_path_for_branch(
        &repo,
        &repo.list_worktrees()?,
        &dest,
        None,
    )?;
    let state = env
        .vibe_settings
        .as_deref()
        .ok_or_else(|| crate::recipe::invalid("missing settings root"))?;
    let members = crate::repo_settings::project_members(env, state)?;
    let task = crate::recipe::task::materialize(&dest, branch, &members)?;
    crate::ops_remove::task::record(&dest, state, &task)?;
    // Only explicitly registered folders can contribute loose files. Never infer
    // an anchor from a common parent (it could be the entire home directory).
    for member in members.iter().filter(|m| m.folder) {
        match crate::recipe::task::link_loose(&member.source, &dest) {
            Ok(warnings) => {
                for warning in warnings {
                    eprintln!("{warning}");
                }
            }
            Err(e) => eprintln!("Loose files skipped: {e}"),
        }
    }
    let cd_path = (!opts.no_cd).then(|| dest.clone());
    if let (Some(file), Some(path)) = (&env.directive_cd_file, &cd_path) {
        write_cd_directive(file, path)?;
    }
    Ok(SwitchReport {
        request_trust: request_trust(env, &dest),
        target_path: dest,
        cd_path,
        branch: None,
        created: true,
        branch_created: !task.members.is_empty(),
        clobbered_backup: None,
        slot: None,
        hydration: Default::default(),
        hydrated_count: 0,
        skipped_dir_symlinks: vec![],
        synced_source_mtimes: 0,
        executed_exit_code: None,
        family_id: None,
        parent_family_id: None,
        parent_branch: None,
        parent_oid: None,
        transfer_mode: None,
        pending_op_id: None,
        protected_paths: Default::default(),
    })
}

// Only the creating process can supply provenance; never infer it from a branch.
pub(super) fn creation_origin() -> Option<crate::lifetime::WorktreeOrigin> {
    use crate::lifetime::WorktreeOrigin::*;
    match std::env::var("VIBE_WORKTREE_ORIGIN").ok()?.as_str() {
        "automation-run" | "automation" => Some(AutomationRun),
        "bot-workspace" | "bot" => Some(BotWorkspace),
        "orchestration-worker" | "orchestration" => Some(OrchestrationWorker),
        _ => None,
    }
}

#[test]
fn cleanup_origin_on_switch_creation() {
    use crate::lifetime::{WorktreeOrigin, cleanup_origin};
    use std::process::Command;
    // Isolate the process environment from parallel switch tests.
    if std::env::var_os("VIBE_TEST_SWITCH_ORIGIN_CHILD").is_none() {
        for origin in ["automation-run", "bot-workspace", "orchestration-worker"] {
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["cleanup_origin_on_switch_creation", "--nocapture"])
                .env("VIBE_TEST_SWITCH_ORIGIN_CHILD", "1")
                .env("VIBE_WORKTREE_ORIGIN", origin)
                .output()
                .unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "{output:?}"
            );
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    for args in [
        vec!["init", "-b", "main", "repo"],
        vec![
            "-C",
            "repo",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-m",
            "initial",
        ],
    ] {
        assert!(
            Command::new("git")
                .current_dir(dir.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let opts = SwitchOptions {
        target: "topic".into(),
        path: Some(dir.path().join("fresh")),
        require_new_branch: true,
        no_init: true,
        ..Default::default()
    };
    let report = run_switch(&root, &WtEnv::empty(), &opts).unwrap();
    let expected: WorktreeOrigin = serde_json::from_value(serde_json::Value::String(
        std::env::var("VIBE_WORKTREE_ORIGIN").unwrap(),
    ))
    .unwrap();
    assert!(report.created);
    assert_eq!(
        cleanup_origin(&root.join(".git"), &report.target_path).unwrap(),
        Some(expected)
    );
}

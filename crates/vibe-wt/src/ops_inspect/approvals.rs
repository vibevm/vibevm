#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{approvals_path, project_key};
use crate::config::{ApprovalsStore, CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::RepoContext;
use crate::hooks::HookPhase;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Action executed by [`run_approvals`].
/// ```
/// use vibe_wt::ops_inspect::ApprovalsAction;
/// let act = ApprovalsAction::List { all: false };
/// assert!(matches!(act, ApprovalsAction::List { all: false }));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ApprovalsAction {
    /// List approved hook templates (for current repo, or all repos when `all = true`).
    List {
        /// Show approvals for all repositories instead of only the current repository.
        all: bool,
    },
    /// Approve explicit command templates (or all hooks from current `.vwt.toml` if empty).
    Add {
        /// Raw command templates to approve for the current repository.
        commands: Vec<String>,
    },
    /// Clear approvals for the current repository (or all repositories when `all = true`).
    Clear {
        /// Clear approvals across all repositories.
        all: bool,
    },
}

/// Structured output returned by [`run_approvals`].
/// ```
/// use std::collections::BTreeMap;
/// use vibe_wt::ops_inspect::ApprovalsReport;
/// let rep = ApprovalsReport {
///     action: "list".into(), approvals_path: None, projects: BTreeMap::new(),
/// };
/// assert_eq!(rep.action, "list");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ApprovalsReport {
    /// Action performed (`list`, `add`, `revoke`, or `clear`).
    pub action: String,
    /// Path to host settings, if resolved from [`WtEnv`].
    pub approvals_path: Option<PathBuf>,
    /// Exact repo key -> approved raw templates.
    pub projects: BTreeMap<String, Vec<String>>,
}

/// Inspect, add, or clear machine-local hook approvals in host settings.
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_inspect::{ApprovalsAction, run_approvals};
/// let dir = tempfile::tempdir().unwrap();
/// let mut env = WtEnv::empty();
/// env.xdg_config_home = Some(dir.path().join("cfg"));
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// let added = run_approvals(dir.path(), &env, &ApprovalsAction::Add { commands: vec!["cargo check".into()] }).unwrap();
/// assert_eq!(added.projects.len(), 1);
/// let cleared = run_approvals(dir.path(), &env, &ApprovalsAction::Clear { all: false }).unwrap();
/// assert!(cleared.projects.is_empty());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_approvals(
    cwd: &Path,
    env: &WtEnv,
    action: &ApprovalsAction,
) -> WtResult<ApprovalsReport> {
    run_approvals_with_consent(cwd, env, action, true, false, false)
}

/// Require consent for bulk approval only when requested by the caller.
/// ```
/// let _ = vibe_wt::ops_inspect::run_approvals_with_consent;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_approvals_with_consent(
    cwd: &Path,
    env: &WtEnv,
    action: &ApprovalsAction,
    yes: bool,
    is_tty: bool,
    require_empty_add_consent: bool,
) -> WtResult<ApprovalsReport> {
    use std::io::IsTerminal;
    let interactive_tty =
        is_tty && std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    run_approvals_with_io(
        cwd,
        env,
        action,
        yes,
        interactive_tty,
        require_empty_add_consent,
        &mut std::io::stdin().lock(),
        &mut std::io::stderr(),
    )
}
/// Use injected streams for the bulk approval prompt. Only an affirmative answer grants consent.
/// ```
/// let _ = vibe_wt::ops_inspect::run_approvals_with_io;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[allow(clippy::too_many_arguments)]
pub fn run_approvals_with_io(
    cwd: &Path,
    env: &WtEnv,
    action: &ApprovalsAction,
    yes: bool,
    interactive_tty: bool,
    require_empty_add_consent: bool,
    input: &mut dyn std::io::BufRead,
    err_out: &mut dyn std::io::Write,
) -> WtResult<ApprovalsReport> {
    let approvals_path = approvals_path(env)?;
    let mut store = ApprovalsStore::manage(env)?;

    let (action, projects) = match action {
        ApprovalsAction::List { all: true } => ("list", store.projects),
        ApprovalsAction::List { all: false } => {
            ("list", report_project(&store, &project_key(cwd)?))
        }
        ApprovalsAction::Clear { all } => {
            store = ApprovalsStore::update_host(env, |s| revoke(s, cwd, &[], *all).map(drop))?;
            ("clear", store.projects)
        }
        ApprovalsAction::Add { commands } => {
            let repo = RepoContext::discover(cwd)?;
            let key = repo
                .git_common_dir
                .to_str()
                .ok_or_else(|| crate::recipe::invalid("invalid repository path"))?
                .to_owned();
            let pair = crate::recipe::RecipePair::load(
                repo.worktree_root.as_deref().unwrap_or(&repo.repo_root),
            )?;
            let to_approve: Vec<String> = if commands.is_empty() {
                let cfg = ResolvedConfig::load(
                    &repo,
                    repo.worktree_root.as_deref(),
                    env,
                    &CliConfigOverrides::default(),
                )?;
                let mut seen = std::collections::BTreeSet::new();
                HookPhase::all()
                    .into_iter()
                    .flat_map(|phase| phase.commands_in(&cfg.hooks))
                    .filter(|cmd| !cmd.trim().is_empty())
                    .cloned()
                    .chain(
                        cfg.resources
                            .iter()
                            .flat_map(crate::config::ResourceSpec::approval_commands)
                            .map(str::to_owned),
                    )
                    .filter(|cmd| seen.insert(cmd.clone()))
                    .collect()
            } else {
                commands.clone()
            };
            if commands.is_empty() && require_empty_add_consent && !yes {
                let mut unapproved = Vec::new();
                for cmd in &to_approve {
                    if !store.is_approved(&key, cmd) && !unapproved.contains(cmd) {
                        unapproved.push(cmd.clone());
                    }
                }
                if !unapproved.is_empty() {
                    let mut line = String::new();
                    if interactive_tty {
                        let io = |e| WtError::io(&approvals_path, e);
                        writeln!(
                            err_out,
                            "Unapproved {} in .vwt.toml:",
                            if unapproved.len() == 1 {
                                "hook command"
                            } else {
                                "hook commands"
                            }
                        )
                        .map_err(io)?;
                        for cmd in &unapproved {
                            writeln!(err_out, "  {}", crate::display::safe_text(cmd))
                                .map_err(io)?;
                        }
                        write!(
                            err_out,
                            "Approve {} for this repository? [y/N] ",
                            crate::display::count_noun(
                                unapproved.len(),
                                "hook command",
                                "hook commands"
                            )
                        )
                        .map_err(io)?;
                        err_out.flush().map_err(io)?;
                        input.read_line(&mut line).map_err(io)?;
                    }
                    if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                        return Err(WtError::HookApprovalRequired {
                            repo_key: key,
                            phase: "hooks-approve".to_owned(),
                            commands: unapproved,
                        });
                    }
                }
            }
            store = ApprovalsStore::update_host(env, |s| {
                if pair.snapshot
                    != crate::recipe::RecipePair::load(
                        repo.worktree_root.as_deref().unwrap_or(&repo.repo_root),
                    )?
                    .snapshot
                {
                    return Err(crate::recipe::invalid("recipe changed"));
                }
                for cmd in &to_approve {
                    s.approve(&key, cmd)?
                }
                Ok(())
            })?;
            ("add", report_project(&store, &key))
        }
    };
    Ok(ApprovalsReport {
        action: action.to_owned(),
        approvals_path: Some(approvals_path),
        projects,
    })
}
fn report_project(store: &ApprovalsStore, repo: &str) -> BTreeMap<String, Vec<String>> {
    let commands: Vec<_> = ApprovalsStore::project_domains(repo)
        .iter()
        .filter_map(|k| store.projects.get(k))
        .flatten()
        .cloned()
        .collect();
    if commands.is_empty() {
        BTreeMap::new()
    } else {
        BTreeMap::from([(repo.to_owned(), commands)])
    }
}
/// Revoke exact templates, all approvals for this repository, or all repositories.
/// ```
/// let _ = vibe_wt::ops_inspect::run_revoke_approvals;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_revoke_approvals(
    cwd: &Path,
    env: &WtEnv,
    commands: &[String],
    all: bool,
) -> WtResult<ApprovalsReport> {
    if all && !commands.is_empty() {
        return Err(WtError::InvalidInput {
            field: "hooks revoke".to_owned(),
            reason: "`--all` cannot be combined with explicit command templates".to_owned(),
        });
    }
    let approvals_path = approvals_path(env)?;
    let mut key = None;
    let store = ApprovalsStore::update_host(env, |s| {
        key = revoke(s, cwd, commands, all)?;
        Ok(())
    })?;
    let projects = match key {
        Some(k) => report_project(&store, &k),
        None => store.projects,
    };
    Ok(ApprovalsReport {
        action: "revoke".to_owned(),
        approvals_path: Some(approvals_path),
        projects,
    })
}
fn revoke(
    store: &mut ApprovalsStore,
    cwd: &Path,
    commands: &[String],
    all: bool,
) -> WtResult<Option<String>> {
    if all {
        *store = ApprovalsStore::default();
        return Ok(None);
    }
    let key = project_key(cwd)?;
    store.revoke_scoped(&key, commands)?;
    for domain in ApprovalsStore::project_domains(&key) {
        if let Some(entries) = store.projects.get_mut(&domain) {
            entries.retain(|cmd| !commands.is_empty() && !commands.contains(cmd));
            if entries.is_empty() {
                store.projects.remove(&domain);
            }
        }
    }
    Ok(Some(key))
}

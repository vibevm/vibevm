#![deny(unsafe_code)]
//! Vibe-specific post-init work; Git, slots and approvals stay in `vibe-wt`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub(crate) mod agent;
mod agent_switch;
mod hydrate;
mod net;
use crate::{cli::wt::WtArgs, output::Context};
use anyhow::{Result, bail};
use hydrate::{DependencyReport, hydrate};
use serde::Serialize;
use std::{
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};
use vibe_workspace::system_prompt::hydrate::PrefixHydrationReport;
use vibe_wt::{HostHooks, WtCli, WtCommand, WtEnv, WtError, display::DisplayPolicy};

pub(crate) fn cleanup_removed(common: &Path, paths: &[PathBuf]) {
    let settings = vibe_core::settings::settings_dir();
    // Git uses display-form paths; stealth bindings use filesystem-canonical identities.
    let common = match common.canonicalize() {
        Ok(path) => path,
        Err(e) => {
            eprintln!("stealth cleanup: {e}");
            return;
        }
    };
    for path in paths {
        #[cfg(windows)]
        let path = &windows_key_path(path);
        if let Err(e) = vibe_workspace::user_project::stealth::cleanup_worktree_stealth_artifacts(
            settings.as_deref(),
            &common,
            path,
        ) {
            eprintln!("stealth cleanup for {}: {e:#}", path.display());
        }
    }
}

// Stored slots and Git registrations have already lost their verbatim prefix.
#[cfg(windows)]
fn windows_key_path(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path.to_owned();
    };
    match prefix.kind() {
        Prefix::Disk(_) => {
            let mut p = std::ffi::OsString::from(r"\\?\");
            p.push(path);
            PathBuf::from(p)
        }
        Prefix::UNC(server, share) => {
            parts.next(); // root separator
            Path::new(r"\\?\UNC")
                .join(server)
                .join(share)
                .join(parts.as_path())
        }
        _ => path.to_owned(),
    }
}

fn mutation_cwd(
    dir: Option<&Path>,
    env: &WtEnv,
    command: &WtCommand,
    json: bool,
) -> Result<PathBuf> {
    use vibe_wt::recover::{Verdict, resolve};
    match resolve(dir, env, None, command, json)? {
        Verdict::Ready(p) => Ok(p),
        Verdict::Recovered(p) | Verdict::RecoverAndStop(p) => bail!(
            "working directory recovered to {}; command not run. Review destination and retry",
            p.display()
        ),
    }
}

pub(crate) fn run(ctx: &Context, args: WtArgs, offline: bool) -> Result<i32> {
    let result = run_inner(ctx, args, offline);
    if let Err(e) = &result
        && let Some(wt @ WtError::GitIndexLocked { .. }) = e.downcast_ref::<WtError>()
    {
        return Err(
            crate::exit_code::GitIndexLocked(vibe_wt::display::format_user_error(wt)).into(),
        );
    }
    if !ctx.is_json()
        && !ctx.is_plain()
        && !ctx.is_quiet()
        && !ctx.is_unattended()
        && let Err(e) = &result
        && !crate::exit_code::is_cancelled(e)
        && let Some(wt) = e.downcast_ref::<WtError>()
        && vibe_wt::display::print_terminal_error(wt, &[])
    {
        return Ok(crate::exit_code::classify(e).exit.into());
    }
    result.map_err(sanitize_wt_anyhow)
}

pub(crate) fn sanitize_wt_anyhow(err: anyhow::Error) -> anyhow::Error {
    use vibe_wt::display::{format_user_error, strip_spec_uris};
    if crate::exit_code::is_cancelled(&err) {
        return err;
    }
    if err.is::<crate::exit_code::GitIndexLocked>() {
        return crate::exit_code::GitIndexLocked(strip_spec_uris(&format!("{err:#}"))).into();
    }
    for (idx, cause) in err.chain().enumerate() {
        if let Some(wt) = cause.downcast_ref::<WtError>() {
            let rendered = format_user_error(wt);
            if idx == 0 {
                return anyhow::Error::msg(rendered);
            }
            let outer: Vec<_> = err
                .chain()
                .take(idx)
                .map(|c| strip_spec_uris(&c.to_string()))
                .filter(|s| !s.is_empty())
                .collect();
            return anyhow::Error::msg(format!("{}: {rendered}", outer.join(": ")));
        }
    }
    let full = format!("{err:#}");
    if full.contains("spec://") {
        anyhow::Error::msg(strip_spec_uris(&full))
    } else {
        err
    }
}

fn run_inner(ctx: &Context, args: WtArgs, offline: bool) -> Result<i32> {
    let mut env = WtEnv::from_process();
    if args.config.is_some() {
        env.config_path.clone_from(&args.config);
    }
    use super::tree::tui::settings::ui_prefs::UiLaunchMode;
    let command = if let Some(command) = args.command {
        anyhow::ensure!(
            args.launch.default_mode.is_none() && args.launch.launch_mode.is_none(),
            "launch and --default-mode options cannot be combined with a worktree verb"
        );
        command
    } else {
        let root = std::env::current_dir()?.join(args.chdir.as_deref().unwrap_or(Path::new(".")));
        let Some(mode) = super::files::mode(&args.launch, &root)? else {
            return Ok(0);
        };
        if args.launch.launch_mode.is_none()
            && (ctx.is_json()
                || ctx.is_unattended()
                || ctx.is_plain()
                || !io::stdin().is_terminal()
                || !io::stdout().is_terminal())
        {
            if !ctx.is_quiet() {
                eprintln!(
                    "Usage: vibe wt <command>\n\n  Worktrees:             switch, init, remove, relocate, swap, sleep, wake, branch\n  Changes & Integration: diff, squash, rebase, advance, merge, publish\n  Inspection & Recovery: status, list, family, undo, trash, df, doctor\n  Agents & Maintenance:  agent, prune, hooks, resources, shell, for-each\n\nRun `vibe wt --help` for all commands and options."
                );
            }
            return Ok(2);
        }
        super::files::require_terminal(ctx)?;
        if mode != UiLaunchMode::Simple {
            super::files::worktrees(&root, mode, offline)?;
            return Ok(0);
        }
        use clap::Parser;
        WtCli::try_parse_from(["vwt", "switch"])?.command
    };
    if matches!(command, WtCommand::Agent(_)) {
        let cwd = mutation_cwd(args.chdir.as_deref(), &env, &command, ctx.is_json())?;
        if let WtCommand::Agent(cmd) = command {
            return agent::run(ctx, &cwd, &env, args.yes, offline, cmd.args);
        }
    }
    let cli = WtCli {
        chdir: args.chdir,
        config: args.config,
        yes: args.yes,
        json: ctx.is_json(),
        verbose: ctx.verbose_requested(),
        plain: ctx.is_plain() || ctx.is_unattended(),
        quiet: ctx.is_quiet(),
        offline,
        command,
    };
    let display = DisplayPolicy::resolve(
        &cli,
        &env,
        io::stdout().is_terminal(),
        io::stderr().is_terminal(),
        console::Term::stderr().features().wants_emoji(),
    );
    let http = net::Transport { offline };
    let host_error = |field: &str, e: anyhow::Error| WtError::InvalidInput {
        field: field.into(),
        reason: format!("{e:#}"),
    };
    let picker_agent = |path: &Path| match agent::run_picker(ctx, path, &env, offline) {
        Ok(0) => Ok(()),
        Ok(code) => Err(WtError::CommandExit {
            command: "agent".into(),
            code: Some(code),
        }),
        Err(e) => Err(host_error("agent", e)),
    };
    let ready = |source: Option<&Path>, dest: Option<&Path>, mode, report: &serde_json::Value| {
        let published;
        let (report, project) = if report["pending_op_id"].as_str().is_some() {
            let root = source
                .ok_or_else(|| host_error("project", anyhow::anyhow!("missing parent checkout")))?;
            let repo = vibe_wt::RepoContext::discover(root)?;
            let mut child: vibe_wt::SwitchReport = serde_json::from_value(report.clone())
                .map_err(|e| host_error("project", e.into()))?;
            let project = hydrate_child_project(&repo, source, mode, &child)
                .map_err(|e| host_error("project", e))?;
            child.pending_op_id = None;
            published = serde_json::to_value(child).map_err(|e| host_error("project", e.into()))?;
            (&published, project)
        } else {
            (
                report,
                dest.map(|dst| hydrate(source, dst, mode))
                    .transpose()
                    .map_err(|e| host_error("project", e))?
                    .flatten(),
            )
        };
        if ctx.is_json() {
            #[derive(Serialize)]
            struct Envelope<'a> {
                #[serde(flatten)]
                worktree: &'a serde_json::Value,
                project: Option<ProjectReport>,
            }
            ctx.emit_json(&Envelope {
                worktree: report,
                project,
            })
            .map_err(|e| host_error("output", e))?;
        } else if !ctx.is_quiet() {
            let text = |field: &str| {
                report[field]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .flat_map(|ch| {
                        if ch.is_control() {
                            ch.escape_default().collect::<Vec<_>>()
                        } else {
                            vec![ch]
                        }
                    })
                    .collect::<String>()
            };
            if report["in_place"].as_bool() == Some(true) {
                let dry = report["dry_run"].as_bool() == Some(true);
                let label = text("place_label");
                let id = text("place_id");
                let place_ref = if label.is_empty() || label == id {
                    id
                } else {
                    format!("{label} ({id})")
                };
                println!(
                    "{} place {} to branch {}\n  path: {}",
                    if dry { "Would switch" } else { "Switched" },
                    place_ref,
                    text("branch"),
                    text("target_path")
                );
                if let Some(warning) = report["resource_state_warning"].as_str() {
                    for (i, line) in warning.lines().enumerate() {
                        let line: String = line
                            .chars()
                            .flat_map(|ch| {
                                if ch.is_control() {
                                    ch.escape_default().collect::<Vec<_>>()
                                } else {
                                    vec![ch]
                                }
                            })
                            .collect();
                        eprintln!(
                            "{}{}",
                            if i == 0 { "Warning: " } else { "" },
                            line.replace("vwt resources recreate ", "vibe wt resources recreate ")
                        );
                    }
                }
            } else if report.get("worktree_path").is_some() {
                println!(
                    "{} {} (slot {})",
                    if report["dry_run"].as_bool() == Some(true) {
                        "Would initialize"
                    } else {
                        "Initialized"
                    },
                    text("worktree_path"),
                    report["slot"]
                );
            } else {
                println!("Switched to {}", text("target_path"));
            }
            if let Some(p) = project {
                print_project(&p);
            }
        }
        Ok(())
    };
    Ok(HostHooks {
        transport: Some(&http),
        on_removed: Some(&cleanup_removed),
        exec_agent: Some(&picker_agent),
        open_full: Some(&|path| {
            super::files::worktrees(path, UiLaunchMode::Full, offline)
                .map_err(|e| host_error("worktrees", e))
        }),
        display_override: Some(display),
        offline,
    }
    .run_with_ready(cli, &env, &ready)?)
}

pub(crate) fn hydrate_and_finalize_child(
    repo: &vibe_wt::RepoContext,
    child: &vibe_wt::SwitchReport,
) -> Result<()> {
    let source = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("Missing parent worktree"))?;
    hydrate_child_project(repo, Some(source), None, child).map(|_| ())
}

fn hydrate_child_project(
    repo: &vibe_wt::RepoContext,
    source: Option<&Path>,
    mode: Option<vibe_wt::CliLinkMode>,
    child: &vibe_wt::SwitchReport,
) -> Result<Option<ProjectReport>> {
    let id = child
        .pending_op_id
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("created child missing pending operation"))?;
    let result = (|| -> Result<_> {
        let project =
            hydrate::hydrate_protected(source, &child.target_path, mode, &child.protected_paths)?;
        vibe_wt::finalize_pending_child(
            repo,
            id,
            child
                .transfer_mode
                .ok_or_else(|| anyhow::anyhow!("missing transfer mode"))?,
        )?;
        Ok(project)
    })();
    if let Err(e) = result {
        let mark = vibe_wt::mark_pending_child_partial(repo, id);
        bail!(
            "Partial child {} (operation {id}): {e:#}; partial marker: {mark:?}; not retried",
            child.target_path.display()
        );
    }
    result
}

#[derive(Serialize)]
struct ProjectReport {
    dependencies: DependencyReport,
    prefix: PrefixHydrationReport,
    rebuilt: bool,
}
fn print_project(p: &ProjectReport) {
    if let Some(hint) = p.dependencies.hint {
        println!(
            "Unresolved slots: {}; {hint}",
            p.dependencies.unresolved.join(", ")
        );
    }
    if p.rebuilt {
        println!("Rebuilt boot prefix");
    } else if p.prefix.needs_rebuild {
        println!("Boot prefix needs rebuild (vibe prompt build)");
    } else {
        println!("Hydrated {} boot files", p.prefix.hydrated_files);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exit_code_preserves_git_index_locked_through_sanitization() {
        use crate::exit_code::{GitIndexLocked, as_exit_code, stamp_classification};
        let err = anyhow::Error::new(GitIndexLocked("index.lock busy (spec://internal)".into()))
            .context("commit");
        let sanitized = sanitize_wt_anyhow(err);
        assert_eq!(as_exit_code(&sanitized), std::process::ExitCode::from(73));
        let mut payload = serde_json::json!({"error": sanitized.to_string()});
        stamp_classification(&mut payload, &sanitized);
        assert_eq!(payload["error"]["code"], "git-index-locked");
        assert_eq!(payload["error"]["message"], "commit: index.lock busy");
    }

    #[test]
    fn sanitizer_preserves_context_and_cancellation() {
        let missing = || {
            anyhow::Error::new(WtError::WorktreeNotFound {
                query: "missing".into(),
            })
        };
        let direct = sanitize_wt_anyhow(missing()).to_string();
        assert!(
            direct.contains("Why:") && direct.contains("Fix:") && !direct.contains("spec://"),
            "{direct}"
        );
        let wrapped = sanitize_wt_anyhow(missing().context("outer host context (spec://internal)"));
        assert_eq!(wrapped.to_string(), format!("outer host context: {direct}"));
        let other =
            sanitize_wt_anyhow(anyhow::anyhow!("failure (spec://internal)").context("outer"));
        assert_eq!(other.to_string(), "outer: failure");
        let interrupted = dialoguer::Error::from(io::Error::new(
            io::ErrorKind::Interrupted,
            "the question was interrupted",
        ));
        let cancelled = sanitize_wt_anyhow(anyhow::Error::new(interrupted).context("prompt"));
        assert!(crate::exit_code::is_cancelled(&cancelled));
        assert_eq!(
            crate::exit_code::as_exit_code(&cancelled),
            std::process::ExitCode::from(130)
        );
    }
}

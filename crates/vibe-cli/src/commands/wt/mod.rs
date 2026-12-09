//! Vibe-specific post-init work; Git, slots and approvals stay in `vibe-wt`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

mod hydrate;
mod net;
use crate::{
    cli::wt::{ExecArgs, WtArgs},
    output::Context,
};
use anyhow::{Result, bail};
use hydrate::{DependencyReport, hydrate};
use serde::Serialize;
use std::{
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};
use vibe_workspace::system_prompt::hydrate::PrefixHydrationReport;
use vibe_wt::{HostHooks, WtCli, WtCommand, WtEnv, WtError, display::DisplayPolicy};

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

fn picker_exec(ctx: &Context, cwd: &Path) -> Result<()> {
    let agents = ["claude", "codex", "qwen", "opencode", "pi", "hermes", "agy"];
    if let Some(i) = dialoguer::Select::new()
        .with_prompt("Launch agent")
        .items(agents)
        .interact_opt()?
    {
        let agent = agents[i].parse().map_err(anyhow::Error::msg)?;
        super::wt_exec::run(
            ctx,
            cwd,
            ExecArgs {
                agent,
                worktree: None,
                dry_run: false,
                no_store_access: false,
                use_prefix: false,
                no_prefix: false,
                agy_carrier: None,
                args: Vec::new(),
            },
        )?;
    }
    Ok(())
}

pub(crate) fn run(ctx: &Context, args: WtArgs, offline: bool) -> Result<i32> {
    let mut env = WtEnv::from_process();
    if args.config.is_some() {
        env.config_path.clone_from(&args.config);
    }
    let command = match args.command {
        crate::cli::wt::WtCommand::Exec(cmd) => {
            let cwd = mutation_cwd(
                args.chdir.as_deref(),
                &env,
                &WtCommand::Recover,
                ctx.is_json(),
            )?;
            super::wt_exec::run(ctx, &cwd, cmd)?;
            return Ok(0);
        }
        crate::cli::wt::WtCommand::Standalone(command) => command,
    };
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
    let exec = |path: &Path| picker_exec(ctx, path).map_err(|e| host_error("exec", e));
    let ready = |source: Option<&Path>, dest: Option<&Path>, mode, report: &serde_json::Value| {
        let project = dest
            .map(|dst| hydrate(source, dst, mode))
            .transpose()
            .map_err(|e| host_error("project", e))?
            .flatten();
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
            if report.get("worktree_path").is_some() {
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
        exec_agent: Some(&exec),
        display_override: Some(display),
        offline,
    }
    .run_with_ready(cli, &env, &ready)?)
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

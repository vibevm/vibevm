//! Cache-only and repository-independent entry points precede recovery.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::cli::{HooksSubcommand, StatuslineFormat, TrashSubcommand};
use crate::recover::{Verdict, resolve as recover};

pub(super) fn resolve(
    args: &WtCli,
    env: &WtEnv,
    policy: DisplayPolicy,
) -> WtResult<Option<PathBuf>> {
    let cwd = || match &args.chdir {
        Some(d) if d.is_absolute() => Some(d.clone()),
        other => std::env::current_dir()
            .ok()
            .or_else(|| env.repo_root_hint.clone())
            .map(|p| other.as_ref().map_or_else(|| p.clone(), |d| p.join(d))),
    };
    match &args.command {
        WtCommand::Statusline(c) => {
            let fmt = match (policy, c.format) {
                (DisplayPolicy::Json, _) => StatuslineFormat::Json,
                (DisplayPolicy::Plain | DisplayPolicy::Ascii, StatuslineFormat::Ansi) => {
                    StatuslineFormat::Plain
                }
                (_, fmt) => fmt,
            };
            if policy != DisplayPolicy::Quiet {
                println!(
                    "{}",
                    crate::list::statusline(&cwd().unwrap_or_default(), fmt)
                );
            }
        }
        WtCommand::Shell(c) => {
            crate::shell::configure(&c.action, env, policy)?;
            if args.json {
                print_json(&serde_json::json!({"ok":true}))?;
            }
        }
        WtCommand::ShellInit(c) => print!(
            "{}",
            crate::shell::shell_init_with_bin(c.shell, &c.cmd, &c.bin)?
        ),
        WtCommand::Internal(c) => match &c.action {
            InternalSubcommand::Complete { shell, index, argv } => print!(
                "{}",
                crate::shell::complete(cwd().as_deref(), *shell, *index, argv)
            ),
            InternalSubcommand::RunPipeline { digest } => {
                crate::hooks::run_pipeline(io::stdin().lock(), digest)?
            }
            InternalSubcommand::DrainTrash { .. } => return Ok(Some(PathBuf::new())),
        },
        command => {
            // Tell recovery which inspect commands can safely continue after a shell move.
            let class = match command {
                WtCommand::Eval(_)
                | WtCommand::Hooks(crate::cli::HooksArgs {
                    action: HooksSubcommand::Status { .. } | HooksSubcommand::Logs { .. },
                })
                | WtCommand::Trash(crate::cli::TrashArgs {
                    action: TrashSubcommand::Status,
                })
                | WtCommand::Approvals(crate::cli::ApprovalsArgs {
                    action: ApprovalsSubcommand::List { .. },
                }) => &WtCommand::Recover,
                _ => command,
            };
            return match recover(
                args.chdir.as_deref(),
                env,
                None,
                class,
                policy == DisplayPolicy::Json,
            )? {
                Verdict::Ready(p) | Verdict::Recovered(p) => Ok(Some(p)),
                Verdict::RecoverAndStop(p) => Err(WtError::InvalidInput {
                    field: "cwd".into(),
                    reason: format!(
                        "recovered to {}; command not run. Review destination and retry",
                        safe_text(&p.display().to_string())
                    ),
                }),
            };
        }
    }
    Ok(None)
}

pub(super) fn resolve_readonly_cwd(args: &WtCli) -> WtResult<PathBuf> {
    let p = match &args.chdir {
        Some(d) if d.is_absolute() => d.clone(),
        d => std::env::current_dir()
            .map_err(|e| WtError::io(".", e))?
            .join(d.as_deref().unwrap_or(Path::new(""))),
    };
    if !std::fs::metadata(&p)
        .map_err(|e| WtError::io(&p, e))?
        .is_dir()
    {
        return Err(commands::invalid("not a directory"));
    }
    Ok(p)
}

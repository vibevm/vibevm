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
        WtCommand::Shell(crate::cli::ShellArgs {
            action: crate::cli::ShellSubcommand::Init(c),
        })
        | WtCommand::ShellInit(c) => print!(
            "{}",
            crate::shell::shell_init_with_bin(c.shell, &c.cmd, &c.bin)?
        ),
        WtCommand::Shell(c) => {
            crate::shell::configure(&c.action, env, policy)?;
            if args.json {
                print_json(&serde_json::json!({"ok":true}))?;
            }
        }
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
                    action:
                        HooksSubcommand::Status { .. }
                        | HooksSubcommand::Logs { .. }
                        | HooksSubcommand::Approved { .. },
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
/// Print the current checkout without opening the family store or reserving slots.
/// ```
/// use vibe_wt::cli::print_bare_tty_summary;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn print_bare_tty_summary(chdir: Option<&Path>, env: &WtEnv) -> WtResult<()> {
    use crate::selector::{resolve_effective_port_slot, unlocked_slot_map};
    crate::git::audit::without_preview_writes(|| {
        let cwd = match chdir {
            Some(d) => d.to_owned(),
            None => std::env::current_dir()
                .or_else(|e| env.repo_root_hint.clone().ok_or(e))
                .map_err(|e| WtError::io(".", e))?,
        };
        match crate::RepoContext::discover(&cwd) {
            Ok(r) if r.worktree_root.is_some() => {
                let wt = r.worktree_root.as_deref().unwrap_or(&cwd);
                let slot = resolve_effective_port_slot(&r, &unlocked_slot_map(&r), wt)
                    .map_or_else(|| "-".into(), |s| s.to_string());
                let branch = r
                    .list_worktrees()?
                    .into_iter()
                    .find(|w| w.path == wt)
                    .and_then(|w| w.branch)
                    .unwrap_or_else(|| "(detached)".into());
                let dirty = crate::ops_remove::gates::dirty_files_porcelain_z(&r, wt)?;
                println!(
                    "Repository: {}\nWorktree: {} ({}, slot {slot}, {} changes)",
                    safe_text(&r.repo_name),
                    safe_text(&wt.display().to_string()),
                    safe_text(&branch),
                    dirty.len()
                );
            }
            Ok(_) | Err(WtError::NotAGitRepo { .. }) => println!("Not inside a Git worktree."),
            Err(e) => return Err(e),
        }
        println!(
            "Hint: run `vwt switch` to pick or create a worktree, or `vwt --help` for commands."
        );
        Ok(())
    })
}

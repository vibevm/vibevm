//! Branch CLI and concise in-place switch report adapters.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{
    display::{DisplayPolicy, safe_text},
    *,
};
use clap::{Args, Subcommand};
use std::path::Path;
/// Inspect or mutate local branches.
/// ```
/// use vibe_wt::cli::BranchArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct BranchArgs {
    /// Preview branch mutation without modifying Git refs or family metadata.
    #[arg(long = "dry-run", global = true)]
    pub dry_run: bool,
    #[command(subcommand)]
    pub command: Option<BranchCommand>,
}
impl BranchArgs {
    /// Whether this invocation can mutate the repository.
    /// ```
    /// let b = vibe_wt::cli::BranchArgs { dry_run: false, command: None }; assert!(!b.is_mutation());
    /// ```
    pub fn is_mutation(&self) -> bool {
        !self.dry_run && !matches!(self.command, None | Some(BranchCommand::List { .. }))
    }
    /// Whether this invocation belongs to zero-write dispatch.
    /// ```
    /// let b = vibe_wt::cli::BranchArgs { dry_run: false, command: None }; assert!(b.is_preview());
    /// ```
    pub fn is_preview(&self) -> bool {
        self.dry_run || matches!(self.command, None | Some(BranchCommand::List { .. }))
    }
}
/// Local branch operations.
/// ```
/// use vibe_wt::cli::BranchCommand;
/// ```
#[derive(Debug, Clone, Subcommand)]
#[command(long_about = None)]
pub enum BranchCommand {
    /// List local branches and cached remote observations.
    List {
        #[arg(long)]
        only_shelved: bool,
        #[arg(long)]
        only_unmerged: bool,
    },
    /// Create a branch without creating a checkout.
    Create {
        name: String,
        #[arg(long = "from", visible_alias = "base")]
        from: Option<String>,
        #[arg(long)]
        target: Option<String>,
    },
    /// Rename a local branch, preserving the physical place label.
    Rename { old_name: String, new_name: String },
    /// Delete an unoccupied local branch with recovery history.
    Delete {
        #[arg(short = 'd', long = "delete")]
        safe_delete: bool,
        #[arg(short = 'D', long = "force", visible_alias = "force-delete")]
        force_delete: bool,
        name: String,
    },
    /// Set a branch's merge target.
    SetTarget {
        branch: String,
        target: String,
        #[arg(long)]
        also_parent: bool,
    },
    /// Set a branch's logical parent.
    Adopt {
        branch: String,
        parent: String,
        #[arg(long)]
        also_target: bool,
        #[arg(long)]
        recompute_fork: bool,
    },
}
fn json(v: &impl serde::Serialize) -> WtResult<()> {
    println!(
        "{}",
        serde_json::to_string_pretty(v).map_err(|e| WtError::InvalidInput {
            field: "output".into(),
            reason: e.to_string()
        })?
    );
    Ok(())
}
pub(crate) fn run(cwd: &Path, env: &WtEnv, a: BranchArgs, p: DisplayPolicy) -> WtResult<()> {
    let c = a.command.unwrap_or(BranchCommand::List {
        only_shelved: false,
        only_unmerged: false,
    });
    let r = match c {
        BranchCommand::List {
            only_shelved,
            only_unmerged,
        } => {
            let r = run_branch_list(cwd, env, only_shelved, only_unmerged)?;
            if p == DisplayPolicy::Json {
                json(&r)?;
            } else if p != DisplayPolicy::Quiet {
                for b in r.branches {
                    println!(
                        "{}  {:?}{}",
                        safe_text(&b.name),
                        b.home,
                        if b.shelf_id.is_some() { " [shelf]" } else { "" }
                    );
                }
            }
            return Ok(());
        }
        BranchCommand::Create { name, from, target } => run_branch_create(
            cwd,
            env,
            &name,
            from.as_deref(),
            target.as_deref(),
            a.dry_run,
        )?,
        BranchCommand::Rename { old_name, new_name } => {
            run_branch_rename(cwd, env, &old_name, &new_name, a.dry_run)?
        }
        BranchCommand::Delete {
            name, force_delete, ..
        } => run_branch_delete(cwd, env, &name, force_delete, a.dry_run)?,
        BranchCommand::SetTarget {
            branch,
            target,
            also_parent,
        } => run_branch_set_target(cwd, env, &branch, &target, also_parent, a.dry_run)?,
        BranchCommand::Adopt {
            branch,
            parent,
            also_target,
            recompute_fork,
        } => run_branch_adopt(
            cwd,
            env,
            &branch,
            &parent,
            also_target,
            recompute_fork,
            a.dry_run,
        )?,
    };
    if p == DisplayPolicy::Json {
        return json(&r);
    }
    if p != DisplayPolicy::Quiet {
        let verb = match (r.action.as_str(), a.dry_run) {
            ("create", true) => "Would create",
            ("rename", true) => "Would rename",
            ("delete", true) => "Would delete",
            ("set-target", true) => "Would set merge target for",
            (_, true) => "Would adopt",
            ("create", false) => "Created",
            ("rename", false) => "Renamed",
            ("delete", false) => "Deleted",
            ("set-target", false) => "Set merge target for",
            _ => "Adopted",
        };
        println!("{verb} branch {}", safe_text(&r.branch));
    }
    Ok(())
}
pub(super) fn options(
    c: super::SwitchArgs,
    yes: bool,
    tty: bool,
) -> WtResult<InPlaceSwitchOptions> {
    Ok(InPlaceSwitchOptions {
        target: SwitchOptions::require_target(c.target)?,
        in_place: c.in_place,
        create: c.create,
        base: c.base,
        execute: c.execute.into_iter().chain(c.execute_args).collect(),
        no_cd: c.no_cd,
        yes,
        is_tty: tty,
    })
}
pub(super) fn print_switch(r: &InPlaceSwitchReport, p: DisplayPolicy) -> WtResult<()> {
    if p == DisplayPolicy::Json {
        return json(r);
    }
    if p != DisplayPolicy::Quiet {
        println!(
            "Switched place {} to branch {} at {}",
            safe_text(&r.display_coordinate),
            safe_text(&r.branch),
            safe_text(&r.target_path.display().to_string())
        );
        warn(&r.resource_state_warning);
    }
    Ok(())
}
pub(super) fn print_preview(r: &InPlaceSwitchDryRunReport, p: DisplayPolicy) -> WtResult<()> {
    if p == DisplayPolicy::Json {
        return json(r);
    }
    if p != DisplayPolicy::Quiet {
        println!(
            "Would switch place {} to branch {} at {}",
            safe_text(&r.place_label),
            safe_text(&r.branch),
            safe_text(&r.target_path.display().to_string())
        );
        warn(&r.resource_state_warning);
    }
    Ok(())
}
fn warn(w: &Option<String>) {
    if let Some(w) = w {
        eprintln!("Warning: {}", safe_text(w));
    }
}

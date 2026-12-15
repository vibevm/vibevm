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
                print_table(&r);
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
        let short = safe_text(crate::family::display_branch_name(&r.branch));
        let suffix = match r.action.as_str() {
            "rename" => format!(
                "{} to {short}",
                safe_text(
                    r.previous_branch
                        .as_deref()
                        .map(crate::family::display_branch_name)
                        .unwrap_or("?")
                )
            ),
            "delete" if r.preserved_shelf_id.is_some() => format!(
                "{short} (shelf {} preserved)",
                safe_text(r.preserved_shelf_id.as_deref().unwrap_or(""))
            ),
            "set-target" if r.merge_target.is_some() => format!(
                "{short} -> {}",
                safe_text(crate::family::display_branch_name(
                    r.merge_target.as_deref().unwrap_or("")
                ))
            ),
            "adopt" if r.logical_parent.is_some() => format!(
                "{short}, parent {}{}",
                safe_text(crate::family::display_branch_name(
                    r.logical_parent.as_deref().unwrap_or("")
                )),
                r.merge_target
                    .as_deref()
                    .map(|t| format!(
                        ", target {}",
                        safe_text(crate::family::display_branch_name(t))
                    ))
                    .unwrap_or_default()
            ),
            _ => short,
        };
        println!("{verb} branch {suffix}");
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
            "Switched place {} to branch {}\n  path: {}",
            format_place_ref(&r.place_label, &r.place_id),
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
            "Would switch place {} to branch {}\n  path: {}",
            format_place_ref(&r.place_label, &r.place_id),
            safe_text(&r.branch),
            safe_text(&r.target_path.display().to_string())
        );
        warn(&r.resource_state_warning);
    }
    Ok(())
}
fn warn(w: &Option<String>) {
    if let Some(w) = w {
        for (i, line) in w.lines().enumerate() {
            eprintln!(
                "{}{}",
                if i == 0 { "Warning: " } else { "" },
                safe_text(line)
            );
        }
    }
}

fn format_place_ref(label: &str, id: &str) -> String {
    if label.is_empty() || label == id {
        safe_text(id)
    } else {
        format!("{} ({})", safe_text(label), safe_text(id))
    }
}
fn print_table(r: &BranchListReport) {
    use crate::family::{BranchHome, display_branch_name, local_branch_ref};
    if r.branches.is_empty() {
        println!("No branches found.");
        return;
    }
    let mut rows = vec![[
        "BRANCH".to_owned(),
        "WHERE".into(),
        "TARGET".into(),
        "STATE".into(),
    ]];
    for b in &r.branches {
        let location = match &b.home {
            BranchHome::Active { place_id } | BranchHome::Deferred { place_id } => {
                let verb = if matches!(b.home, BranchHome::Active { .. }) {
                    "open"
                } else {
                    "deferred"
                };
                let label = b
                    .place_label
                    .as_deref()
                    .filter(|l| !l.is_empty() && *l != place_id);
                let suffix = label
                    .map(|l| format!(" ({})", safe_text(l)))
                    .unwrap_or_default();
                format!("{verb} in {}{suffix}", safe_text(place_id))
            }
            BranchHome::Shelved => "shelved".into(),
            BranchHome::RemoteOnly { .. } => "remote".into(),
        };
        let mut state = vec![
            b.tip_oid
                .as_deref()
                .map(|o| format!("@{}", safe_text(&o[..o.len().min(7)])))
                .unwrap_or_else(|| "no-ref".into()),
            if b.full_ref == local_branch_ref(&r.default_branch) {
                "default"
            } else if !b.has_own_commits {
                "no commits"
            } else if b.integrated && b.has_own_commits {
                "merged"
            } else {
                "unmerged"
            }
            .into(),
        ];
        if !b.shelf_layers.is_empty() {
            state.push(format!("shelf: {}", b.shelf_layers.join(" + ")));
        } else if b.shelf_id.is_some() {
            state.push("has shelf".into());
        }
        if let Some(pr) = b
            .remote_cache
            .as_ref()
            .and_then(|rc| rc.pull_request.as_ref())
        {
            state.push(format!("PR #{} {}", pr.number, safe_text(&pr.state)));
        }
        rows.push([
            safe_text(&b.name),
            location,
            b.merge_target
                .as_deref()
                .map(|t| safe_text(display_branch_name(t)))
                .unwrap_or_else(|| "-".into()),
            state.join(", "),
        ]);
    }
    let widths: Vec<_> = (0..3)
        .map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0))
        .collect();
    for row in rows {
        for i in 0..3 {
            print!(
                "{}{}  ",
                row[i],
                " ".repeat(widths[i] - row[i].chars().count())
            );
        }
        println!("{}", row[3]);
    }
}

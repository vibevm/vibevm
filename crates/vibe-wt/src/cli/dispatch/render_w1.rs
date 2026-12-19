#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{
    ops_dry_run::{MergeDryRunReport, RemoveDryRunReport},
    ops_merge::MergeReport,
    ops_remove::{RemoveReport, UnmergedBranchNotice},
};
fn deadline(ts: Option<u64>) -> String {
    ts.and_then(|ts| chrono::DateTime::from_timestamp(ts as i64, 0))
        .map(|d| {
            format!(
                "kept until {}; restore with: vwt undo or vwt trash restore",
                d.format("%Y-%m-%d %H:%M UTC")
            )
        })
        .unwrap_or_default()
}
fn extras(
    ts: Option<u64>,
    lines: &mut Vec<String>,
    paths: &[String],
    notice: Option<&UnmergedBranchNotice>,
    backup: Option<&str>,
) {
    if !paths.is_empty() {
        lines.push(format!(
            "Preserved in trash outside Git ({}): {}{}",
            paths.len(),
            paths[..paths.len().min(5)].join(", "),
            ts.map(|_| format!(" ({})", deadline(ts)))
                .unwrap_or_default()
        ))
    }
    if let Some(u) = notice {
        lines.push(format!(
            "Branch `{}` kept ({} vs `{}`, {}); reopen: `{}` | delete: `{}`",
            u.branch,
            crate::display::count_noun(
                u.unmerged_commits as usize,
                "unmerged commit",
                "unmerged commits"
            ),
            u.target_branch,
            u.remote_status,
            u.reopen_command,
            u.delete_command
        ))
    }
    if let Some(b) = backup {
        lines.push(format!("Backup ref: {b}"))
    }
}
pub(super) fn print_remove_human(r: &RemoveReport, footer: bool) {
    let mut lines = vec![format!(
        "Removed worktree {}{}",
        r.worktree_path.display(),
        if r.purged_immediately {
            " (purged immediately)"
        } else {
            ""
        }
    )];
    if !r.cancelled_hook_runs.is_empty() {
        lines.push(format!(
            "Cancelled {}: {}",
            crate::display::count_noun(
                r.cancelled_hook_runs.len(),
                "active background hook run",
                "active background hook runs"
            ),
            r.cancelled_hook_runs.join(", ")
        ))
    }
    let mut deleted = 0;
    let mut kept = 0;
    for n in &r.removed_nodes {
        if n.branch_deleted {
            deleted += 1
        } else if n.branch.is_some() {
            kept += 1
        }
        if r.removed_nodes.len() > 1 {
            lines.push(format!(
                "{}: {}",
                n.worktree_path.display(),
                if n.branch_deleted {
                    "branch deleted"
                } else {
                    "checkout removed"
                }
            ))
        }
        extras(
            n.retain_until_epoch_secs,
            &mut lines,
            &n.preserved_outside_git,
            n.unmerged_branch.as_ref(),
            n.backup_ref.as_deref(),
        );
    }
    for m in &r.reparent_missing {
        lines.push(format!("{}: {}; {}", m.rel_path, m.reason, m.remedy))
    }
    lines.push(format!(
        "Removed {}, preserved {}, deleted {}.",
        crate::display::count_noun(r.removed_nodes.len(), "worktree", "worktrees"),
        crate::display::count_noun(kept, "branch", "branches"),
        crate::display::count_noun(deleted, "branch", "branches")
    ));
    for l in lines {
        println!("{}", safe_text(&l))
    }
    if footer && r.undo_id.is_some() {
        println!("Undo: vwt undo")
    }
}
pub(super) fn print_merge_human(r: &MergeReport, footer: bool, policy: DisplayPolicy) {
    let mut lines = vec![format!(
        "Merged {} -> {} ({:.8} -> {:.8})",
        r.source_branch, r.target_branch, r.old_target_oid, r.new_target_oid
    )];
    lines.extend(r.preserved_reason.clone());
    if r.no_changes {
        lines.push("No new commits to merge".into());
    }
    if !r.also_deleted_branches.is_empty() {
        lines.push(format!(
            "Also deleted integrated branches: {}",
            r.also_deleted_branches.join(", ")
        ));
    }
    if let Some(b) = &r.switched_to_branch {
        lines.push(format!("Retained place switched to {b}"));
    }
    if !r.carried_outside_git.is_empty() {
        lines.push(format!(
            "Carried outside Git: {}",
            r.carried_outside_git.join(", ")
        ));
    }
    lines.extend(r.remote_notice.clone());
    extras(
        r.retain_until_epoch_secs,
        &mut lines,
        &r.preserved_outside_git,
        None,
        None,
    );
    if let Some(mut h) = crate::display::human(policy) {
        let a = h.arrow();
        h.block(&lines[1..]);
        h.finish(
            &format!(
                "Merged {} {a} {} ({:.7} {a} {:.7})",
                r.source_branch, r.target_branch, r.old_target_oid, r.new_target_oid
            ),
            footer && r.undo_id.is_some(),
        );
        return;
    }
    for l in lines {
        println!("{}", safe_text(&l))
    }
    if footer && r.undo_id.is_some() {
        println!("Undo: vwt undo")
    }
}
pub(super) fn print_merge_carry_dry_run_human(
    p: &crate::ops_merge::target_resolve::MergeCarryDryRunPreview,
) {
    for line in format_merge_dry_run_human(&p.base) {
        println!("{}", safe_text(&line));
    }
    println!(
        "Carry outside Git: {}",
        safe_text(&p.carry_paths.join(", "))
    );
}
pub(super) fn print_merge_branch_dry_run_human(p: &serde_json::Value) {
    println!(
        "Would merge branch {} into {} (fast-forwardable: {}, shelf: {})",
        safe_text(p["source_branch"].as_str().unwrap_or("")),
        safe_text(p["target_branch"].as_str().unwrap_or("")),
        p["fast_forwardable"],
        p["has_shelf"]
    );
    if let Some(notice) = p["remote_notice"].as_str() {
        println!("{}", safe_text(notice));
    }
}
pub(super) fn print_special_merge_preview(
    cwd: &Path,
    env: &WtEnv,
    c: &super::super::MergeArgs,
    policy: DisplayPolicy,
) -> WtResult<bool> {
    use crate::ops_merge::target_resolve::*;
    validate_branch_merge_cli_flags(
        c.branch.as_deref(),
        c.rebase,
        c.squash,
        c.message.as_deref(),
        &c.carry,
        c.purge_now,
    )?;
    let target = c.target.as_deref().or(c.named_target.as_deref());
    if let Some(branch) = c.branch.as_deref() {
        let p = preview_merge_branch_readonly(cwd, env, branch, target)?;
        match policy {
            DisplayPolicy::Json => print_json(&p)?,
            DisplayPolicy::Quiet => (),
            _ => print_merge_branch_dry_run_human(&p),
        }
    } else if !c.carry.is_empty() {
        let opts = MergeOptions {
            target: target.map(str::to_owned),
            rebase: c.rebase,
            squash: c.squash,
            message: c.message.clone(),
            keep: c.keep,
            carry_paths: c.carry.clone(),
            ..Default::default()
        };
        let p = preview_merge_with_carry(cwd, env, &opts, c.purge_now)?;
        match policy {
            DisplayPolicy::Json => print_json(&p)?,
            DisplayPolicy::Quiet => (),
            _ => print_merge_carry_dry_run_human(&p),
        }
    } else {
        return Ok(false);
    }
    Ok(true)
}
pub(super) fn format_remove_dry_run_human(r: &RemoveDryRunReport) -> Vec<String> {
    let mut lines = vec![];
    let mut kept = 0;
    let mut deleted = 0;
    for n in r.nodes.iter().rev() {
        let indent = "  ".repeat(n.depth);
        let action = if n.would_delete_branch {
            deleted += 1;
            if n.force_delete {
                "force-delete"
            } else {
                "delete"
            }
        } else if n.branch.is_some() {
            kept += 1;
            "keep"
        } else {
            "detached"
        };
        let retention = if n.would_purge_immediately {
            "purge immediately".into()
        } else {
            format!("trash ({})", deadline(n.retain_until_epoch_secs))
        };
        lines.push(format!(
            "{indent}Would remove worktree {}: {retention}; {action} branch {}",
            n.worktree_path.display(),
            n.branch.as_deref().unwrap_or("-")
        ));
        if let Some(slot) = n.reclaimed_slot {
            lines.push(format!("{indent}  release slot {slot}"))
        }
        let mut details = vec![];
        extras(
            n.retain_until_epoch_secs,
            &mut details,
            &n.preserved_outside_git,
            n.unmerged_branch.as_ref(),
            n.would_create_backup_ref.as_deref(),
        );
        lines.extend(details.into_iter().map(|d| format!("{indent}  {d}")));
    }
    for m in &r.reparent_missing {
        lines.push(format!("{}: {}; {}", m.rel_path, m.reason, m.remedy))
    }
    for p in &r.reparent_rehydrated {
        lines.push(format!("Would rehydrate {p}"))
    }
    lines.push(format!(
        "Would remove {}, preserve {}, delete {}.",
        crate::display::count_noun(r.nodes.len(), "worktree", "worktrees"),
        crate::display::count_noun(kept, "branch", "branches"),
        crate::display::count_noun(deleted, "branch", "branches")
    ));
    lines
}
pub(super) fn format_merge_dry_run_human(r: &MergeDryRunReport) -> Vec<String> {
    let mut lines = vec![format!(
        "Would merge {} into {}",
        r.source_branch, r.target_branch
    )];
    lines.extend(r.preserved_reason.clone());
    if r.would_purge_immediately {
        lines.push("Would purge immediately".into())
    }
    extras(
        None,
        &mut lines,
        &r.preserved_outside_git,
        None,
        r.would_create_backup_ref.as_deref(),
    );
    lines
}
pub(super) fn format_bytes(n: u64) -> String {
    let mut value = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if value < 1024.0 || unit == "TiB" {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.0;
    }
    unreachable!()
}
pub(super) fn run_and_render_df(
    cwd: &Path,
    env: &WtEnv,
    all: bool,
    policy: DisplayPolicy,
) -> WtResult<()> {
    let progress = policy.progress("Measuring worktree disk usage", None);
    let result = crate::ops_inspect::run_df(cwd, env, all);
    progress.finish(if result.is_ok() {
        State::Done
    } else {
        State::Failed
    });
    let report = result?;
    match policy {
        DisplayPolicy::Json => print_json(&report)?,
        DisplayPolicy::Quiet => (),
        _ => {
            if let Some(h) = crate::display::human(policy) {
                super::terminal::df(h, &report)
            } else {
                print_df_table(&report)
            }
        }
    }
    Ok(())
}
pub(super) fn print_df_table(report: &DfReport) {
    let headers = [
        "REPO",
        "BRANCH",
        "APPARENT",
        "PHYSICAL",
        "UNIQUE",
        "SLEEPABLE",
        "SAVED",
    ];
    let rows: Vec<[String; 7]> = report
        .entries
        .iter()
        .map(|e| {
            [
                safe_text(&e.repo_name),
                safe_text(e.branch.as_deref().unwrap_or("(detached)")),
                format_bytes(e.apparent_bytes),
                format_bytes(e.physical_bytes),
                format_bytes(e.unique_bytes),
                format_bytes(e.sleep_reclaimable_bytes),
                format_bytes(e.cow_saved_bytes),
            ]
        })
        .collect();
    let sum_unique = report
        .entries
        .iter()
        .fold(0u64, |n, e| n.saturating_add(e.unique_bytes));
    let sum_sleepable = report
        .entries
        .iter()
        .fold(0u64, |n, e| n.saturating_add(e.sleep_reclaimable_bytes));
    let total = [
        "TOTAL".into(),
        "".into(),
        format_bytes(report.total_apparent_bytes),
        format_bytes(report.total_physical_bytes),
        format_bytes(sum_unique),
        format_bytes(sum_sleepable),
        format_bytes(report.total_cow_saved_bytes),
    ];
    let mut widths = headers.map(|s| s.chars().count());
    for row in rows
        .iter()
        .chain((report.entries.len() > 1).then_some(&total))
    {
        for (i, col) in row.iter().enumerate() {
            widths[i] = widths[i].max(col.chars().count());
        }
    }
    let aligned = |cols: &[String; 7]| {
        cols.iter()
            .enumerate()
            .map(|(i, s)| {
                let pad = " ".repeat(widths[i].saturating_sub(s.chars().count()));
                if i < 2 {
                    format!("{s}{pad}")
                } else {
                    format!("{pad}{s}")
                }
            })
            .collect::<Vec<_>>()
            .join("  ")
    };
    println!("{}  PATH", aligned(&headers.map(str::to_owned)));
    for (entry, row) in report.entries.iter().zip(&rows) {
        println!(
            "{}  {}{}",
            aligned(row),
            if entry.sleeping { "[sleeping] " } else { "" },
            safe_text(&entry.worktree_path.to_string_lossy())
        );
        if let Some(drift) = &entry.rustc_drift {
            println!("  rustc drift: {}", safe_text(drift));
        }
    }
    if !report.external_targets.is_empty() {
        println!("External build targets:");
        for t in &report.external_targets {
            println!(
                "  {} {} apparent={} physical={} worktrees={}{}",
                safe_text(&t.target_path.to_string_lossy()),
                t.owner_kind,
                format_bytes(t.apparent_bytes),
                format_bytes(t.physical_bytes),
                t.referencing_worktrees.len(),
                if t.shared_by_multiple {
                    " [shared]"
                } else {
                    ""
                }
            );
        }
    }
    if report.entries.len() > 1 {
        let percent = if report.total_apparent_bytes > 0 {
            format!(
                " ({:.1}%)",
                100.0 * report.total_cow_saved_bytes as f64 / report.total_apparent_bytes as f64
            )
        } else {
            String::new()
        };
        println!("{}{percent}", aligned(&total));
    }
}

pub(super) fn print_for_each(report: &ForEachReport) {
    for r in &report.results {
        let branch = r.branch.as_deref().unwrap_or("(detached)");
        println!(
            "[{}] {} ({})",
            r.exit_code.unwrap_or(-1),
            safe_text(branch),
            safe_text(&r.worktree_path.to_string_lossy())
        );
    }
}

mod removal;
pub(super) use removal::{removed, removing};

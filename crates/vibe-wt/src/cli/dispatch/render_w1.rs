specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{
    ops_dry_run::{MergeDryRunReport, RemoveDryRunReport},
    ops_merge::MergeReport,
    ops_remove::{RemoveReport, UnmergedBranchNotice},
};
fn extras(
    lines: &mut Vec<String>,
    paths: &[String],
    notice: Option<&UnmergedBranchNotice>,
    backup: Option<&str>,
) {
    if !paths.is_empty() {
        lines.push(format!(
            "Preserved in trash outside Git ({}): {}",
            paths.len(),
            paths[..paths.len().min(5)].join(", ")
        ))
    }
    if let Some(u) = notice {
        lines.push(format!(
            "Branch `{}` kept ({} unmerged commit(s) vs `{}`, {}); reopen: `{}` | delete: `{}`",
            u.branch,
            u.unmerged_commits,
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
pub(super) fn print_remove_human(r: &RemoveReport) {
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
            "Cancelled active background hook run(s): {}",
            r.cancelled_hook_runs.join(", ")
        ))
    }
    extras(
        &mut lines,
        &r.preserved_outside_git,
        r.unmerged_branch.as_ref(),
        r.backup_ref.as_deref(),
    );
    for l in lines {
        println!("{}", safe_text(&l))
    }
}
pub(super) fn print_merge_human(r: &MergeReport) {
    let mut lines = vec![format!(
        "Merged {} -> {} ({:.8} -> {:.8})",
        r.source_branch, r.target_branch, r.old_target_oid, r.new_target_oid
    )];
    lines.extend(r.preserved_reason.clone());
    extras(&mut lines, &r.preserved_outside_git, None, None);
    for l in lines {
        println!("{}", safe_text(&l))
    }
}
pub(super) fn format_remove_dry_run_human(r: &RemoveDryRunReport) -> Vec<String> {
    let mut lines = vec![format!(
        "Would remove worktree {}",
        r.worktree_path.display()
    )];
    if r.would_purge_immediately {
        lines.push("Would purge immediately".into())
    }
    extras(
        &mut lines,
        &r.preserved_outside_git,
        r.unmerged_branch.as_ref(),
        r.would_create_backup_ref.as_deref(),
    );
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
        &mut lines,
        &r.preserved_outside_git,
        None,
        r.would_create_backup_ref.as_deref(),
    );
    lines
}
fn bytes(n: u64) -> String {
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
pub(super) fn print_df_table(report: &DfReport) {
    for entry in &report.entries {
        let branch = entry.branch.as_deref().unwrap_or("(detached)");
        println!(
            "{:<16} {:<18} apparent={} physical={} saved={} {}",
            safe_text(&entry.repo_name),
            safe_text(branch),
            bytes(entry.apparent_bytes),
            bytes(entry.physical_bytes),
            bytes(entry.cow_saved_bytes),
            safe_text(&entry.worktree_path.to_string_lossy())
        );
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
        println!(
            "TOTAL apparent={} physical={} saved={}{}",
            bytes(report.total_apparent_bytes),
            bytes(report.total_physical_bytes),
            bytes(report.total_cow_saved_bytes),
            percent
        );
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

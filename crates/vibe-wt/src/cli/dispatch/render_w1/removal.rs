#![deny(unsafe_code)]
use super::*;
use crate::display::{HumanPrinter, count_noun};
type Printer = HumanPrinter<std::io::Stdout>;
fn detail(
    h: &mut Printer,
    depth: usize,
    paths: &[String],
    notice: Option<&UnmergedBranchNotice>,
    backup: Option<&str>,
    preview: bool,
) {
    let prefix = "  ".repeat(depth + 1);
    let mut line = |s: String| h.paragraph(&prefix, &s, prefix.len() + 2);
    if !paths.is_empty() {
        line(format!(
            "{} outside Git: {}",
            if preview {
                "Would preserve"
            } else {
                "Preserved"
            },
            paths.join(", ")
        ))
    }
    if let Some(u) = notice {
        line(format!(
            "{} branch `{}` ({} vs `{}`, {})",
            if preview { "Would keep" } else { "Kept" },
            u.branch,
            count_noun(
                u.unmerged_commits as usize,
                "unmerged commit",
                "unmerged commits"
            ),
            u.target_branch,
            u.remote_status
        ));
        line(format!("Reopen: `{}`", u.reopen_command));
        line(format!("Delete: `{}`", u.delete_command))
    }
    if let Some(b) = backup {
        line(format!(
            "{}: {b}",
            if preview {
                "Would create backup"
            } else {
                "Backup ref"
            }
        ))
    }
}
fn retention(h: &mut Printer, deadlines: std::collections::BTreeSet<u64>) {
    for ts in deadlines {
        h.paragraph(
            "Retention: ",
            &format!(
                "Until {}; restore with `vwt undo` or `vwt trash restore`.",
                crate::display::format_utc_deadline(ts)
            ),
            11,
        )
    }
}
pub(in crate::cli::dispatch) fn removing(mut h: Printer, r: &RemoveDryRunReport) {
    for c in &r.planned_resources {
        h.paragraph(
            "Resource: ",
            &format!("{} {}: {}", c.name, c.phase, c.rendered),
            10,
        )
    }
    let mut kept = 0;
    let mut deleted = 0;
    for n in r.nodes.iter().rev() {
        h.section();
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
        h.paragraph(
            &indent,
            &format!(
                "Would remove {} ({}); {action} branch {}",
                n.worktree_path.display(),
                if n.would_purge_immediately {
                    "purge immediately"
                } else {
                    "move to trash"
                },
                n.branch.as_deref().unwrap_or("-")
            ),
            indent.len() + 2,
        );
        if let Some(slot) = n.reclaimed_slot {
            h.paragraph(
                &format!("{indent}  "),
                &format!("Would release slot {slot}"),
                indent.len() + 4,
            )
        }
        detail(
            &mut h,
            n.depth,
            &n.preserved_outside_git,
            n.unmerged_branch.as_ref(),
            n.would_create_backup_ref.as_deref(),
            true,
        )
    }
    for m in &r.reparent_missing {
        h.paragraph(
            "Missing: ",
            &format!("{}: {}; {}", m.rel_path, m.reason, m.remedy),
            9,
        )
    }
    for p in &r.reparent_rehydrated {
        h.paragraph("Would rehydrate: ", p, 17)
    }
    retention(
        &mut h,
        r.nodes
            .iter()
            .filter_map(|n| n.retain_until_epoch_secs)
            .collect(),
    );
    h.finish(
        &format!(
            "Would remove {}, preserve {}, delete {}.",
            count_noun(r.nodes.len(), "worktree", "worktrees"),
            count_noun(kept, "branch", "branches"),
            count_noun(deleted, "branch", "branches")
        ),
        false,
    )
}
pub(in crate::cli::dispatch) fn removed(mut h: Printer, r: &RemoveReport, footer: bool) {
    if !r.cancelled_hook_runs.is_empty() {
        h.paragraph("Cancelled hooks: ", &r.cancelled_hook_runs.join(", "), 17)
    }
    let mut kept = 0;
    let mut deleted = 0;
    for n in &r.removed_nodes {
        h.section();
        if n.branch_deleted {
            deleted += 1
        } else if n.branch.is_some() {
            kept += 1
        }
        h.paragraph(
            "Removed: ",
            &format!(
                "{}{}{}",
                n.worktree_path.display(),
                if n.branch_deleted {
                    " (branch deleted)"
                } else {
                    ""
                },
                if r.purged_immediately {
                    " (purged immediately)"
                } else {
                    ""
                }
            ),
            9,
        );
        detail(
            &mut h,
            0,
            &n.preserved_outside_git,
            n.unmerged_branch.as_ref(),
            n.backup_ref.as_deref(),
            false,
        )
    }
    for m in &r.reparent_missing {
        h.paragraph(
            "Missing: ",
            &format!("{}: {}; {}", m.rel_path, m.reason, m.remedy),
            9,
        )
    }
    retention(
        &mut h,
        r.removed_nodes
            .iter()
            .filter_map(|n| n.retain_until_epoch_secs)
            .collect(),
    );
    h.finish(
        &format!(
            "Removed {}, preserved {}, deleted {}.",
            count_noun(r.removed_nodes.len(), "worktree", "worktrees"),
            count_noun(kept, "branch", "branches"),
            count_noun(deleted, "branch", "branches")
        ),
        footer && r.undo_id.is_some(),
    )
}

#![deny(unsafe_code)]
//! Human output for canonical commands; JSON preserves domain reports.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use serde_json::Value;
pub(super) fn show<T: Serialize>(v: &T, p: DisplayPolicy, human: impl FnOnce(&T)) -> WtResult<()> {
    match p {
        DisplayPolicy::Json => print_json(v)?,
        DisplayPolicy::Quiet => (),
        _ => human(v),
    }
    Ok(())
}
fn text(v: &Value) -> String {
    safe_text(v.as_str().unwrap_or("-"))
}
pub(super) fn print_diff(v: &Value) {
    if v["dry_run"] == true {
        println!(
            "Would diff {:.8} against base {:.8}",
            text(&v["source"]),
            text(&v["base"])
        );
        return;
    }
    for line in v["diff"].as_str().unwrap_or_default().lines() {
        println!("{}", safe_text(line));
    }
    if v["truncated"] == true {
        eprintln!("vwt: diff output truncated at 256 KiB");
    }
}
pub(super) fn print_squash(v: &Value, footer: bool) {
    let count = v["count"].as_u64().unwrap_or_default();
    let b = text(&v["branch"]);
    if count < 2 {
        println!(
            "Nothing to squash on {b} ({})",
            crate::display::count_noun(count as usize, "commit", "commits")
        )
    } else if v["dry_run"] == true {
        println!("Would squash {count} commits on {b}")
    } else {
        println!(
            "Squashed {count} commits on {b} into {:.8}",
            text(&v["new"])
        )
    };
    if footer
        && v["count"].as_u64().unwrap_or_default() >= 2
        && v["dry_run"] != true
        && v["undo_id"].is_string()
    {
        println!("Undo: vwt undo")
    }
}
pub(super) fn print_rebase(v: &Value, footer: bool) {
    let b = text(&v["branch"]);
    if v["noop"] == true {
        println!("{b} is up to date")
    } else if v["dry_run"] == true {
        println!("Would rebase {b} onto {:.8}", text(&v["base"]))
    } else {
        println!("Rebased {b} at {:.8}", text(&v["new"]))
    };
    if footer && v["noop"] != true && v["dry_run"] != true && v["undo_id"].is_string() {
        println!("Undo: vwt undo")
    }
}
pub(super) fn print_publish(v: &Value) {
    println!(
        "{} {:.8} to {}:{}",
        if v["dry_run"] == true {
            "Would publish"
        } else {
            "Published"
        },
        text(&v["new"]),
        text(&v["remote"]),
        text(&v["destination"])
    )
}
pub(super) fn print_advance(r: &crate::AdvanceReport, footer: bool) {
    let target = safe_text(&r.target_branch);
    if r.already_up_to_date {
        println!("{target} is up to date")
    } else {
        println!(
            "{} {target} to {:.8}",
            if r.dry_run {
                "Would advance"
            } else {
                "Advanced"
            },
            r.new_target_oid
        )
    }
    if let Some(path) = &r.target_worktree_synced {
        println!(
            "Synced open target worktree {}",
            safe_text(&path.to_string_lossy())
        )
    };
    if footer && !r.dry_run && !r.already_up_to_date && r.undo_id.is_some() {
        println!("Undo: vwt undo")
    }
}
pub(super) fn print_swap(v: &Value, dry: bool, footer: bool) {
    let end = |v: &Value| format!("{} ({})", text(&v["root"]), text(&v["branch"]));
    println!(
        "{} {} and {}",
        if dry { "Would swap" } else { "Swapped" },
        end(&v["a"]),
        end(&v["b"])
    );
    if footer && !dry && v["undo_id"].is_string() {
        println!("Undo: vwt undo")
    }
}
pub(super) fn print_relocate(v: &Value, dry: bool) {
    println!(
        "{} {} to {}",
        if dry { "Would relocate" } else { "Relocated" },
        text(&v["old"]),
        text(&v["new"])
    );
    for warning in v["ide_path_warnings"].as_array().into_iter().flatten() {
        eprintln!("vwt: {}", text(warning))
    }
}
pub(super) fn print_trash_status_human(v: &Value) {
    let rows = v.as_array().map(Vec::as_slice).unwrap_or_default();
    if rows.is_empty() {
        println!("Trash is empty.")
    }
    for row in rows {
        println!(
            "{} {} {} ({})",
            text(&row["id"]),
            text(&row["phase"]),
            text(&row["source"]),
            text(&row["branch"])
        )
    }
}
pub(super) fn print_trash_empty_human(v: &Value) {
    if v["dry_run"] == true {
        println!(
            "Would empty {}",
            crate::display::count_noun(
                v["entries"].as_array().map_or(0, Vec::len),
                "trash entry",
                "trash entries"
            )
        )
    } else if v["already_running"] == true {
        println!("Trash cleanup is already running in another process.")
    } else {
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        let delta = v["observed_free_space_delta"]
            .as_i64()
            .map(|d| format!(", free space {d:+} B"))
            .unwrap_or_default();
        println!(
            "Emptied trash: {} removed, {} blocked ({} B logical deleted){delta}",
            n("removed_entries"),
            n("blocked_entries"),
            n("logical_deleted_bytes")
        )
    }
}
pub(super) fn print_trash_restore_human(r: &crate::ops_trash::TrashRestoreReport) {
    println!(
        "{} {} at {}",
        if r.dry_run {
            "Would restore"
        } else {
            "Restored"
        },
        safe_text(&r.id),
        safe_text(&r.worktree_path.to_string_lossy())
    )
}
pub(super) fn print_hooks_status_human(v: &Value) {
    if v["run_id"].is_string() {
        println!("{}: {}", text(&v["run_id"]), text(&v["state"]))
    } else if let Some(rows) = v["worktrees"].as_object() {
        for (path, row) in rows {
            println!(
                "{}: {} active, latest {}",
                safe_text(path),
                row["active"].as_array().map_or(0, Vec::len),
                text(&row["latest"])
            )
        }
    }
}
pub(super) fn print_approvals_report(
    r: &crate::ops_inspect::ApprovalsReport,
    p: DisplayPolicy,
) -> WtResult<()> {
    if let Some(mut h) = crate::display::human(p) {
        let count = r.projects.values().map(|cmds| cmds.len()).sum();
        for (project, cmds) in &r.projects {
            h.paragraph("Project: ", project, 9);
            for cmd in cmds {
                h.paragraph("  ", cmd, 4)
            }
        }
        let verb = match r.action.as_str() {
            "revoke" => "Revocation complete. Still approved:",
            "add" => "Approval complete. Now approved:",
            "clear" => "Approvals cleared. Remaining:",
            _ => "Recorded",
        };
        h.finish(
            &format!(
                "{verb} {} across {}.",
                crate::display::count_noun(count, "command", "commands"),
                crate::display::count_noun(r.projects.len(), "project", "projects")
            ),
            false,
        );
        return Ok(());
    }
    show(r, p, |r| {
        println!(
            "Approvals ({}): {}",
            r.action,
            crate::display::count_noun(r.projects.len(), "project", "projects")
        );
        if r.action == "list" {
            for (project, cmds) in &r.projects {
                println!("{}:", safe_text(project));
                for c in cmds {
                    println!("  {}", safe_text(c));
                }
            }
        }
    })
}
pub(super) fn print_for_each_human(report: &ForEachReport, capture_output: bool) {
    if !capture_output {
        return super::render_w1::print_for_each(report);
    }
    for r in &report.results {
        println!(
            "[{}] {} ({})",
            r.exit_code.unwrap_or(-1),
            safe_text(r.branch.as_deref().unwrap_or("(detached)")),
            safe_text(&r.worktree_path.to_string_lossy())
        );
        for (label, data, truncated) in [
            ("stdout", &r.stdout, r.stdout_truncated),
            ("stderr", &r.stderr, r.stderr_truncated),
        ] {
            for line in data.as_deref().unwrap_or_default().lines() {
                println!("  {label}: {}", safe_text(line))
            }
            if truncated {
                println!("  {label}: [truncated at 256 KiB]")
            }
        }
    }
}

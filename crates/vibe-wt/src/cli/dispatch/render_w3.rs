#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::safe_text;
pub(crate) fn print_status_human(r: &crate::StatusReport) {
    if !r.in_repository {
        println!("Outside a Git repository");
    } else if let Some(p) = &r.worktree_path {
        use crate::ops_inspect::{StatusBranchState as B, StatusDirtyState as D};
        let branch = match &r.branch_state {
            B::None => "no branch".into(),
            B::Attached { branch, .. } => branch.clone(),
            B::Detached { head_oid } => format!("detached at {head_oid}"),
            B::Unborn { branch } => format!("{branch} (unborn)"),
        };
        let n = r.family_children_count;
        println!(
            "{}{} · {} · slot {}",
            safe_text(&p.to_string_lossy()),
            if r.is_primary { " (primary)" } else { "" },
            safe_text(&branch),
            r.slot.map_or_else(|| "-".into(), |s| s.to_string())
        );
        let text = |v: &Option<String>| safe_text(v.as_deref().unwrap_or("none"));
        println!(
            "Family:     {}, parent {}, {n} {}",
            text(&r.family_node_id),
            text(&r.family_parent_branch),
            if n == 1 { "child" } else { "children" }
        );
        println!(
            "Target:     {} ({} ahead, {} behind, integrated: {})",
            text(&r.effective_target),
            r.ahead_of_target,
            r.behind_target,
            if r.integrated_into_target {
                "yes"
            } else {
                "no"
            }
        );
        let dirty = match &r.dirty_state {
            D::Clean => "clean".into(),
            D::Dirty { count, .. } => format!(
                "{count} uncommitted change{}",
                if *count == 1 { "" } else { "s" }
            ),
            D::Unknown { reason } => safe_text(reason),
        };
        println!(
            "Changes:    {dirty}; Git operation: {}",
            text(&r.git_operation_in_progress)
        );
        super::render_w4::lifecycle(r);
        if let Some(l) = &r.active_lease {
            println!(
                "Lease:      {} (PID {}) {}",
                safe_text(&l.agent),
                l.pid,
                crate::display::format_lease_since(l.acquired_at_epoch_secs)
            );
        }
    } else {
        println!("Bare repository")
    }
    println!(
        "Hooks:      {} active; trash: {} ready",
        r.hooks.active_recorded_count, r.trash.ready_entries
    );
    if let Some(f) = &r.agent_fanout {
        println!(
            "Fan-out:    {} running, {} changed, {} unchanged (removed), {} interrupted",
            f.running, f.changed, f.unchanged_removed, f.interrupted
        );
    }
    if let Some(s) = &r.recent_undo {
        println!("Undo:       {}", safe_text(s))
    }
    println!("Hint:       {}", safe_text(&r.next_step_hint));
}
pub(super) fn print_undo_human(r: &crate::UndoReport) {
    if r.list_mode {
        if r.entries.is_empty() {
            println!("No operations recorded.")
        }
        for e in &r.entries {
            let state = if e.undone_at_ms.is_some() {
                "  (undone)".into()
            } else {
                e.non_undoable_reason
                    .as_ref()
                    .map(|r| format!("  ({})", safe_text(r)))
                    .unwrap_or_default()
            };
            println!(
                "#{}  {}  {}{state}  [{}]",
                e.number,
                e.age_human,
                safe_text(&e.summary),
                safe_text(&e.op_id)
            );
        }
    } else {
        println!(
            "{}: {}",
            if r.dry_run { "Would undo" } else { "Undid" },
            safe_text(&r.summary)
        );
        super::render_w4::planned(&r.planned_resources);
        for p in &r.expired_trash_paths {
            println!(
                "Trash expired for {}; branch only, no folder restored",
                safe_text(&p.to_string_lossy())
            );
        }
    }
}

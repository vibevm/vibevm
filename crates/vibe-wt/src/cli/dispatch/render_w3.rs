#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::safe_text;
pub(crate) fn print_status_human(r: &crate::StatusReport) {
    if !r.in_repository {
        println!("Outside a Git repository")
    } else if let Some(p) = &r.worktree_path {
        println!(
            "{}{} · {:?} · slot {:?}",
            safe_text(&p.to_string_lossy()),
            if r.is_primary { " (primary)" } else { "" },
            r.branch_state,
            r.slot
        );
        println!(
            "Family {:?}, parent {:?}, {} children",
            r.family_node_id, r.family_parent_branch, r.family_children_count
        );
        println!(
            "Target {:?}: {} ahead, {} behind, integrated: {}",
            r.effective_target, r.ahead_of_target, r.behind_target, r.integrated_into_target
        );
        println!(
            "Changes: {:?}; Git operation: {:?}",
            r.dirty_state, r.git_operation_in_progress
        );
        if let Some(l) = &r.active_lease {
            println!(
                "Lease: {} (PID {}) {}",
                safe_text(&l.agent),
                l.pid,
                crate::display::format_lease_since(l.acquired_at_epoch_secs)
            );
        }
    } else {
        println!("Bare repository")
    }
    println!(
        "Hooks: {} active; trash: {} ready",
        r.hooks.active_recorded_count, r.trash.ready_entries
    );
    if let Some(s) = &r.recent_undo {
        println!("Recent undo: {}", safe_text(s))
    }
    println!("Hint: {}", safe_text(&r.next_step_hint));
}
pub(super) fn print_undo_human(r: &crate::UndoReport) {
    if r.list_mode {
        if r.entries.is_empty() {
            println!("No operations recorded.")
        }
        for e in &r.entries {
            println!(
                "{} {} {}",
                safe_text(&e.op_id),
                safe_text(&e.summary),
                if e.undone_at_ms.is_some() {
                    "(undone)".into()
                } else {
                    safe_text(e.non_undoable_reason.as_deref().unwrap_or(""))
                }
            )
        }
    } else {
        println!(
            "{}: {}",
            if r.dry_run { "Would undo" } else { "Undid" },
            safe_text(&r.summary)
        );
        for p in &r.expired_trash_paths {
            println!(
                "Trash expired for {}; branch only, no folder restored",
                safe_text(&p.to_string_lossy())
            );
        }
    }
}

#![deny(unsafe_code)]
use super::{DfReport, format_bytes};
use crate::display::{HumanPrinter, count_noun};
use serde_json::Value;
type Printer = HumanPrinter<std::io::Stdout>;

pub(super) fn status(mut h: Printer, r: &crate::StatusReport) {
    use crate::ops_inspect::{StatusBranchState as B, StatusDirtyState as D};
    if !r.in_repository {
        h.paragraph("", "Not inside a Git repository.", 0)
    } else if let Some(path) = &r.worktree_path {
        let branch = match &r.branch_state {
            B::None => "no branch".into(),
            B::Attached { branch, .. } => branch.clone(),
            B::Detached { head_oid } => format!("detached at {head_oid:.7}"),
            B::Unborn { branch } => format!("{branch} (unborn)"),
        };
        let sep = if h.arrow() == "->" { "|" } else { "·" };
        h.paragraph(
            "",
            &format!(
                "{}{} {sep} {branch} {sep} slot {}",
                path.display(),
                if r.is_primary { " (primary)" } else { "" },
                r.slot.map_or_else(|| "-".into(), |s| s.to_string())
            ),
            2,
        );
        h.section();
        let mut field = |k: &str, v: String| h.paragraph(&format!("{k:<16}"), &v, 16);
        let val = |v: &Option<String>| v.clone().unwrap_or_else(|| "none".into());
        field(
            "Family:",
            format!(
                "{}, parent {}, {}",
                val(&r.family_node_id),
                val(&r.family_parent_branch),
                count_noun(r.family_children_count as usize, "child", "children")
            ),
        );
        field(
            "Target:",
            format!(
                "{} ({} ahead, {} behind)",
                val(&r.effective_target),
                r.ahead_of_target,
                r.behind_target
            ),
        );
        field(
            "Integrated:",
            if r.integrated_into_target {
                "yes"
            } else {
                "no"
            }
            .into(),
        );
        field(
            "Changes:",
            match &r.dirty_state {
                D::Clean => "clean".into(),
                D::Dirty { count, .. } => {
                    count_noun(*count as usize, "uncommitted change", "uncommitted changes")
                }
                D::Unknown { reason } => reason.clone(),
            },
        );
        field("Git operation:", val(&r.git_operation_in_progress));
        if let Some(l) = &r.lifetime {
            field("Lifetime:", format!("{} ({})", l.detail, l.state))
        }
        field(
            "Sleep:",
            if r.sleeping {
                format!(
                    "sleeping ({} reclaimed)",
                    format_bytes(r.sleep_reclaimed_bytes)
                )
            } else {
                format!(
                    "awake ({} reclaimable)",
                    format_bytes(r.sleep_reclaimable_bytes)
                )
            },
        );
        if let Some(b) = &r.build_owner {
            field(
                "Build:",
                format!(
                    "{}{}",
                    b.label,
                    b.wrapper
                        .as_ref()
                        .map(|w| format!(" (wrapper: {w})"))
                        .unwrap_or_default()
                ),
            )
        }
        if r.unreleased_resources_count > 0 {
            field(
                "Resources:",
                format!(
                    "{} unreleased; run `vwt resources status`",
                    r.unreleased_resources_count
                ),
            )
        }
        if let Some(l) = &r.active_lease {
            field(
                "Lease:",
                format!(
                    "{} (PID {}) {}",
                    l.agent,
                    l.pid,
                    crate::display::format_lease_since(l.acquired_at_epoch_secs)
                ),
            )
        }
    } else {
        h.paragraph("", "Bare repository", 0)
    }
    h.paragraph(
        "Hooks:          ",
        &format!("{} active", r.hooks.active_recorded_count),
        16,
    );
    h.paragraph(
        "Trash:          ",
        &format!("{} ready", r.trash.ready_entries),
        16,
    );
    if let Some(f) = &r.agent_fanout {
        h.paragraph(
            "Fan-out:        ",
            &format!(
                "{} running, {} changed, {} unchanged (removed), {} interrupted",
                f.running, f.changed, f.unchanged_removed, f.interrupted
            ),
            16,
        )
    }
    if let Some(u) = &r.recent_undo {
        h.paragraph("Recent undo:    ", u, 16)
    }
    h.section();
    h.paragraph("Hint: ", &r.next_step_hint, 6)
}

pub(super) fn list(mut h: Printer, v: &Value) {
    let entries = v["worktrees"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut cols = vec!["BRANCH", ">SLOT", "STATUS", "LIFETIME"];
    let extra = [
        ("ahead", ">AHEAD"),
        ("behind", ">BEHIND"),
        ("hook", "HOOK"),
        ("ci", "CI"),
        ("disk", ">DISK"),
    ]
    .into_iter()
    .filter(|(k, _)| entries.iter().any(|e| !e[*k].is_null()))
    .collect::<Vec<_>>();
    cols.extend(extra.iter().map(|(_, label)| *label));
    cols.push("PATH");
    let rows = entries
        .iter()
        .map(|e| {
            let text = |k: &str| match &e[k] {
                Value::Null => "-".to_string(),
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            let mut row = vec![
                format!(
                    "{} {}",
                    if e["is_current"] == true { "*" } else { " " },
                    text("branch")
                ),
                text("slot"),
                match e["dirty"].as_bool() {
                    Some(true) => "dirty",
                    Some(false) => "clean",
                    None => "unknown",
                }
                .into(),
                format!(
                    "{}{}{}",
                    text("lifetime_policy"),
                    if e["lifetime_expired"] == true {
                        " expired"
                    } else {
                        ""
                    },
                    if e["sleeping"] == true {
                        " sleeping"
                    } else {
                        ""
                    }
                ),
            ];
            row.extend(extra.iter().map(|(key, _)| text(key)));
            row.push(text("path"));
            row
        })
        .collect::<Vec<_>>();
    h.table(&cols, &rows)
}

pub(super) fn df(mut h: Printer, r: &DfReport) {
    let mut unique = 0u64;
    let mut sleep = 0u64;
    let mut rows = r
        .entries
        .iter()
        .map(|e| {
            unique = unique.saturating_add(e.unique_bytes);
            sleep = sleep.saturating_add(e.sleep_reclaimable_bytes);
            vec![
                e.repo_name.clone(),
                format!(
                    "{}{}",
                    e.branch.as_deref().unwrap_or("detached"),
                    if e.sleeping { " (sleeping)" } else { "" }
                ),
                format_bytes(e.apparent_bytes),
                format_bytes(e.physical_bytes),
                format_bytes(e.unique_bytes),
                format_bytes(e.sleep_reclaimable_bytes),
                format_bytes(e.cow_saved_bytes),
                e.worktree_path.display().to_string(),
            ]
        })
        .collect::<Vec<_>>();
    rows.push(vec![
        "TOTAL".into(),
        String::new(),
        format_bytes(r.total_apparent_bytes),
        format_bytes(r.total_physical_bytes),
        format_bytes(unique),
        format_bytes(sleep),
        format_bytes(r.total_cow_saved_bytes),
        String::new(),
    ]);
    h.table(
        &[
            "REPO",
            "BRANCH",
            ">APPARENT",
            ">PHYSICAL",
            ">UNIQUE",
            ">SLEEPABLE",
            ">SAVED",
            "PATH",
        ],
        &rows,
    );
    h.section();
    h.paragraph(
        "Saved: ",
        &format!(
            "{} ({:.1}%)",
            format_bytes(r.total_cow_saved_bytes),
            100. * r.total_cow_saved_bytes as f64 / r.total_apparent_bytes.max(1) as f64
        ),
        7,
    );
    for e in &r.entries {
        if let Some(d) = &e.rustc_drift {
            h.paragraph(
                "Rustc drift: ",
                &format!("{}: {d}", e.worktree_path.display()),
                13,
            )
        }
    }
    if !r.external_targets.is_empty() {
        h.section();
        for t in &r.external_targets {
            h.paragraph(
                "External target: ",
                &format!(
                    "{} ({}): {} apparent, {} physical, {}",
                    t.target_path.display(),
                    t.owner_kind,
                    format_bytes(t.apparent_bytes),
                    format_bytes(t.physical_bytes),
                    count_noun(t.referencing_worktrees.len(), "worktree", "worktrees")
                ),
                17,
            )
        }
    }
}

pub(super) fn undo(mut h: Printer, r: &crate::UndoReport) {
    if !r.list_mode {
        return super::render_w3::print_undo_human(r);
    }
    if r.entries.is_empty() {
        return h.paragraph("", "No operations recorded.", 0);
    }
    let rows = r
        .entries
        .iter()
        .map(|e| {
            vec![
                e.number.to_string(),
                e.age_human.clone(),
                if e.undone_at_ms.is_some() {
                    "undone".into()
                } else {
                    e.non_undoable_reason
                        .clone()
                        .unwrap_or_else(|| "ready".into())
                },
                e.summary.clone(),
            ]
        })
        .collect::<Vec<_>>();
    h.table(&[">#", "AGE", "STATUS", "OPERATION"], &rows)
}

pub(super) fn hooks(mut h: Printer, v: &Value) {
    if let Some(id) = v["run_id"].as_str() {
        return h.paragraph(
            "Hook: ",
            &format!("{id}: {}", v["state"].as_str().unwrap_or("unknown")),
            6,
        );
    }
    let rows = v["worktrees"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, row)| {
            vec![
                row["active"].as_array().map_or(0, Vec::len).to_string(),
                row["latest"].as_str().unwrap_or("-").to_owned(),
                path.clone(),
            ]
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        h.paragraph("", "No active hooks.", 0)
    } else {
        h.table(&[">ACTIVE", "LATEST", "PATH"], &rows)
    }
}
pub(super) fn trash(mut h: Printer, v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            ["branch", "phase", "source"]
                .iter()
                .map(|k| r[*k].as_str().unwrap_or("-").to_string())
                .collect()
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        h.paragraph("", "Trash is empty.", 0)
    } else {
        h.table(&["BRANCH", "STATE", "PATH"], &rows)
    }
}

pub(super) fn prune(
    mut h: Printer,
    r: &crate::ops_remove::PruneReport,
    branches: Option<&crate::PruneBranchesReport>,
    footer: bool,
) {
    let action = if r.dry_run { "to prune" } else { "pruned" };
    let mut undo = r.candidates.iter().any(|c| c.undo_id.is_some());
    h.paragraph(
        "Worktrees: ",
        &format!(
            "{} {action}, {} skipped",
            r.candidates.len(),
            r.skipped.len()
        ),
        11,
    );
    for c in &r.candidates {
        h.paragraph(
            if r.dry_run {
                "  Would remove: "
            } else {
                "  Removed: "
            },
            &c.branch,
            16,
        );
        for p in &c.planned_resources {
            h.paragraph(
                "    Resource: ",
                &format!("{} {}: {}", p.name, p.phase, p.rendered),
                14,
            )
        }
    }
    for s in &r.skipped {
        let name = s
            .branch
            .clone()
            .unwrap_or_else(|| s.worktree_path.display().to_string());
        h.paragraph("  Skipped: ", &format!("{name}: {}", s.reason), 11);
        if let Some(cmd) = &s.remedy {
            h.paragraph("    Fix: ", cmd, 9)
        }
    }
    if !r.reclaimed_orphan_slots.is_empty() || r.dead_agent_leases_reaped > 0 {
        h.paragraph(
            "  Cleanup: ",
            &format!(
                "{}, {}",
                count_noun(
                    r.reclaimed_orphan_slots.len(),
                    "orphan slot",
                    "orphan slots"
                ),
                count_noun(
                    r.dead_agent_leases_reaped as usize,
                    "dead lease",
                    "dead leases"
                )
            ),
            11,
        )
    }
    if let Some(b) = branches {
        h.section();
        h.paragraph(
            "Branches: ",
            &format!("{} {action}, {} skipped", b.pruned.len(), b.skipped.len()),
            10,
        );
        for row in &b.pruned {
            undo |= row.removed;
            h.paragraph(
                if row.removed {
                    "  Pruned: "
                } else {
                    "  Would prune: "
                },
                &format!("{} (integrated into {})", row.branch, row.target),
                15,
            )
        }
        for row in &b.skipped {
            h.paragraph(
                "  Skipped: ",
                &format!("{}: {}", row.branch, row.reason),
                11,
            )
        }
    }
    h.finish(
        if r.dry_run {
            "Dry run. No changes made."
        } else {
            "Prune complete."
        },
        !r.dry_run && footer && undo,
    )
}

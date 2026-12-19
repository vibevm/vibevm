#![deny(unsafe_code)]
use super::*;
fn text_resolution(mut file: ThreeWayFile, both: bool) -> WtResult<ConflictResolution> {
    if !matches!(
        file.kind,
        ConflictFileKind::BothModified | ConflictFileKind::BothAdded
    ) {
        return Err(bad(
            "binary, special and modify/delete conflicts require a whole-side choice",
        ));
    }
    apply_non_conflicting(&mut file);
    if both {
        let ids: Vec<_> = file
            .chunks
            .iter()
            .filter(|c| !c.resolved && c.kind == ChunkKind::Conflict)
            .map(|c| c.id)
            .collect();
        for id in ids {
            apply_chunk_choice(&mut file, id, ChunkChoice::BothOursFirst)?;
        }
    }
    let remaining = file.chunks.iter().filter(|c| !c.resolved).count();
    if remaining > 0 {
        return Err(bad(format!(
            "{remaining} unresolved conflict chunks remain"
        )));
    }
    Ok(ConflictResolution::ResolvedBytes(render_resolved_bytes(
        &file,
    )?))
}
fn human_conflict_kind(kind: &ConflictFileKind) -> &'static str {
    match kind {
        ConflictFileKind::BothModified => "both modified",
        ConflictFileKind::BothAdded => "both added",
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Ours,
        } => "modified vs deleted (ours kept)",
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Theirs,
        } => "modified vs deleted (theirs kept)",
        ConflictFileKind::Binary => "binary",
        ConflictFileKind::Special => "special",
    }
}
pub(in crate::cli) fn conflicts(cwd: &Path, args: ConflictsArgs, p: DisplayPolicy) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let root = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| bad("working tree required"))?;
    use ConflictsSubcommand::*;
    match args.action {
        List => {
            let set = ConflictSet::inspect(&repo, root)?;
            let mut entries = vec![];
            let mut human_rows = vec![];
            for entry in &set.entries {
                let file = inspect_three_way_conflict(&repo, root, &entry.rel_path)?;
                let chunks = file.chunks.iter().filter(|c| c.kind != ChunkKind::Common);
                let total = chunks.clone().count();
                let unresolved = chunks.filter(|c| !c.resolved).count();
                let detail = if matches!(
                    file.kind,
                    ConflictFileKind::BothModified | ConflictFileKind::BothAdded
                ) {
                    format!(
                        "{total} {}, {unresolved} unresolved",
                        if total == 1 { "chunk" } else { "chunks" }
                    )
                } else {
                    "whole-file choice".into()
                };
                human_rows.push(format!(
                    "{}: {} — {detail}",
                    entry.rel_path,
                    human_conflict_kind(&file.kind)
                ));
                entries.push(json!({"rel_path": entry.rel_path, "kind": file.kind,
                    "has_markers": entry.has_markers, "marker_lines": entry.marker_lines,
                    "total_chunks":total,"unresolved_chunks": unresolved}));
            }
            let operation = set.in_progress.map(|op| format!("{op:?}"));
            emit(
                &json!({"in_progress": operation, "other_in_progress_op": set.other_in_progress_op, "entries": entries}),
                p,
                || {
                    let name = operation.as_deref().or(set.other_in_progress_op.as_deref());
                    let mut header = name.map_or_else(
                        || "No operation in progress".into(),
                        |n| format!("{n} in progress"),
                    );
                    if let (Some(branch), Some(incoming)) =
                        (&set.current_branch, &set.incoming_label)
                    {
                        if branch != incoming {
                            header.push_str(&if set.in_progress == Some(ConflictOpKind::Rebase) {
                                format!(": {branch} onto {incoming}")
                            } else {
                                format!(": {incoming} into {branch}")
                            });
                        }
                    }
                    say(header);
                    for row in human_rows {
                        say(row)
                    }
                },
            )
        }
        Resolve {
            path,
            ours,
            theirs,
            both,
            delete,
            auto_nonconflicting: _,
            dry_run,
        } => {
            if dry_run {
                ensure_unleased_strict_readonly(
                    &repo.git_common_dir,
                    root,
                    "retry conflict resolution",
                )?;
            }
            let file = inspect_three_way_conflict(&repo, root, &path)?;
            let (strategy, description, resolution) = if ours {
                ("ours", "keeping ours", ConflictResolution::AcceptOurs)
            } else if theirs {
                ("theirs", "keeping theirs", ConflictResolution::AcceptTheirs)
            } else if delete {
                ("delete", "deleting file", ConflictResolution::DeleteFile)
            } else {
                (
                    if both { "both" } else { "auto-nonconflicting" },
                    if both {
                        "keeping both sides, ours first"
                    } else {
                        "applying non-conflicting changes"
                    },
                    text_resolution(file, both)?,
                )
            };
            if !dry_run {
                save_resolved_conflict(root, &path, resolution)?;
            }
            message(
                &json!({"path": path, "strategy": strategy, "dry_run": dry_run}),
                p,
                format!(
                    "{} {path} ({description})",
                    verb(dry_run, "resolve", "Resolved")
                ),
            )
        }
        action @ (Continue { .. } | Abort { .. }) => {
            let (continuing, dry_run) = match action {
                Continue { dry_run } => (true, dry_run),
                Abort { dry_run } => (false, dry_run),
                _ => unreachable!(),
            };
            let op = if dry_run {
                ensure_unleased_strict_readonly(
                    &repo.git_common_dir,
                    root,
                    "retry conflict operation",
                )?;
                let set = ConflictSet::inspect(&repo, root)?;
                let op = set
                    .in_progress
                    .ok_or_else(|| bad("unsupported or absent operation"))?;
                if continuing && !set.entries.is_empty() {
                    return Err(bad("unmerged entries or conflict markers remain"));
                }
                op
            } else if continuing {
                let result = continue_in_progress_op_outcome(root)?;
                let op = result.operation;
                let n = result.remaining_conflicts;
                let text = if result.completed {
                    let branch = result
                        .branch
                        .as_ref()
                        .map(|b| format!(" on {b}"))
                        .unwrap_or_default();
                    format!(
                        "{op:?} completed: {}{branch}",
                        result.head_oid.as_deref().unwrap_or("HEAD")
                    )
                } else {
                    format!(
                        "{op:?} continues: {n} {} left",
                        if n == 1 { "conflict" } else { "conflicts" }
                    )
                };
                return message(
                    &json!({"operation":op,"continuing":true,"dry_run":false,"completed":result.completed,"head_oid":result.head_oid,"branch":result.branch,"remaining_conflicts":n}),
                    p,
                    text,
                );
            } else {
                abort_in_progress_op(root)?
            };
            if !continuing
                && !dry_run
                && let Some(mut h) = crate::display::human(p)
            {
                h.finish(&format!("{op:?} aborted"), false);
                return Ok(());
            }
            message(
                &json!({"operation": format!("{op:?}"), "continuing": continuing, "dry_run": dry_run}),
                p,
                format!(
                    "{} {op:?}",
                    if continuing {
                        verb(dry_run, "continue", "Continued")
                    } else {
                        verb(dry_run, "abort", "Aborted")
                    }
                ),
            )
        }
    }
}

//! Writing the fold of a dialect change (PROP-082 FOLD-CLOSURE-FOR-OPENSPEC,
//! ARCHIVE-MOVE): the capability specs through the write half that every
//! fold shares (`super::write`), then the closure, the archive move, the
//! check after writing through the recipe, and the undo.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC");

use vibe_core::manifest::change::{
    CLOSURE_FILE, ClosureOperation, ClosureRecord, DialectPayload, OperationClass,
    dialect_delta_identity,
};
use vibe_dialect::diagnostic::TARGET_EXISTS;
use vibe_dialect::{Diagnostic, Severity};
use vibe_safefs::{Pinned, Project, RenameError};

use super::apply::{FoldOutcome, FoldResult};
use super::dialect::{DialectFold, node_path};
use super::report::FoldPlan;
use super::write::{
    FileWrite, check_drift, finish_applied, first_mismatch, mismatch, restore, result_from_plan,
    write_in_order,
};
use crate::change::{
    DialectChange, DialectChanges, DialectSourceRead, ModelError, read_dialect_changes,
};

/// Write the planned fold of the open dialect change `change` of `read`
/// and verify it.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC"
)]
pub fn apply_dialect_fold(
    selected: &vibe_workspace::SelectedWorkspace,
    read: &DialectChanges,
    change: &DialectChange,
    fold: DialectFold,
) -> Result<FoldResult, ModelError> {
    let plan = &fold.evaluation.plan;
    let mut result = result_from_plan(plan);
    if fold.stopped || plan.refused() {
        return Ok(result);
    }
    let unavailable = || ModelError::Unavailable(format!("the dialect change {}", change.id));
    let source = read.source_of(change).ok_or_else(unavailable)?;
    let edited = fold.edited.as_ref().ok_or_else(unavailable)?;
    let root = &source.source_root;
    let selected_source = match source.anchor {
        vibe_core::manifest::SourceAnchor::Project => Some(&selected.selected_root),
        vibe_core::manifest::SourceAnchor::Target => selected.bound_target.as_ref(),
    };
    if selected_source != Some(root) {
        return Err(ModelError::Unavailable(
            "dialect source no longer matches the selected checkout".into(),
        ));
    }
    vibe_safefs::ensure_safe_component(&fold.archive).map_err(|_| unavailable())?;
    let archive = node_path(
        &source.directory,
        &format!("changes/archive/{}", fold.archive),
    );
    if std::fs::symlink_metadata(root.join(&archive)).is_ok() {
        result.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: TARGET_EXISTS,
            message: format!(
                "the archive directory `{archive}` exists already, so the change cannot be archived"
            ),
            file: Some(archive),
            start_line: None,
            end_line: None,
            address: None,
            fix: Some("rename or remove that archive directory, then apply again".to_string()),
        });
        return Ok(result);
    }
    let mut files: Vec<FileWrite> = fold
        .edits
        .iter()
        .filter_map(|edit| {
            let new = edited
                .files
                .iter()
                .find(|file| file.path == edit.path)?
                .bytes
                .clone();
            let old = source
                .tree
                .files
                .iter()
                .find(|file| file.path == edit.path)
                .map(|file| file.bytes.clone());
            let capability = edit
                .path
                .strip_prefix("specs/")
                .and_then(|rest| rest.strip_suffix("/spec.md"))
                .unwrap_or_default();
            (old.as_ref() != Some(&new)).then(|| FileWrite {
                document: format!("{}/{capability}", change.mount),
                path: node_path(&source.directory, &edit.path),
                old,
                new,
            })
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let project =
        Project::open(root).map_err(|_| ModelError::Unavailable("selected node".to_string()))?;
    if !check_drift(&project, &files, plan, &mut result) {
        return Ok(result);
    }
    let closure = format!("{}/{CLOSURE_FILE}", change.directory);
    let record = closure_record(change, source, selected.selected.as_str(), plan);
    // Publish the closure last. Keeping its previous state in the same write set
    // also covers a failure reported after the closure was published.
    let old = project
        .read_source_bytes(&closure)
        .map_err(|_| ModelError::Unavailable(closure.clone()))?;
    files.push(FileWrite {
        document: String::new(),
        path: closure,
        old,
        new: record.render().into_bytes(),
    });
    if !write_in_order(&project, &files)? {
        result.outcome = FoldOutcome::Restored;
        return Ok(result);
    }
    let parent = node_path(&source.directory, "changes");
    let move_forward = || -> Result<_, RenameError> {
        let changes = project
            .dir(&parent.split('/').collect::<Vec<_>>(), false)
            .map_err(RenameError::Failed)?;
        let open = changes.join(&change.id);
        vibe_safefs::ensure_no_follow_walk(root, &open, false).map_err(RenameError::Failed)?;
        vibe_safefs::ensure_no_follow_walk(root, &changes.join("archive"), true)
            .map_err(RenameError::Failed)?;
        let archived = changes
            .ensure_child("archive")
            .map_err(RenameError::Failed)?;
        let state = changes
            .inspect_child_state(&change.id)
            .map_err(RenameError::Failed)?
            .filter(|s| s.kind == vibe_safefs::EntryStateKind::Directory)
            .ok_or_else(|| RenameError::SourceChanged {
                path: open,
                detail: "expected an open change directory".into(),
            })?;
        move_change(root, &changes, &change.id, &archived, &fold.archive, &state)?;
        Ok((changes, archived, state))
    };
    let (changes, archived, state) = match move_forward() {
        Ok(held) => held,
        Err(error @ RenameError::PossiblyMoved { .. }) => {
            return Err(ModelError::Unavailable(error.to_string()));
        }
        Err(_) => {
            restore(&project, &files)?;
            result.outcome = FoldOutcome::Restored;
            return Ok(result);
        }
    };
    let after = read_dialect_changes(selected).ok();
    let failed = match &after {
        None => Some(None),
        Some(after) => first_mismatch(&fold.evaluation.touched, |document| {
            after.documents.get(document).map(|current| &current.doc)
        })
        .map(Some),
    };
    if let Some(unit) = failed {
        if move_change(root, &archived, &fold.archive, &changes, &change.id, &state).is_err() {
            // The closure is still in the archive; do not recreate the open change.
            files.pop();
            restore(&project, &files)?;
            return Err(ModelError::Unavailable(format!(
                "fold rollback failed: {archive}"
            )));
        }
        restore(&project, &files)?;
        result.outcome = FoldOutcome::Restored;
        result
            .diagnostics
            .push(mismatch(&source.coordinate, unit, &files));
        return Ok(result);
    }
    files.pop(); // Report the closure at its archived path, not its open path.
    let mut written: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
    written.push(format!("{archive}/{CLOSURE_FILE}"));
    finish_applied(&mut result, plan, written);
    Ok(result)
}

/// Check both paths (including all ancestors) for the forward and rollback moves.
fn move_change(
    root: &std::path::Path,
    from: &Pinned,
    name: &str,
    to: &Pinned,
    dest: &str,
    state: &vibe_safefs::EntryState,
) -> Result<(), RenameError> {
    vibe_safefs::ensure_no_follow_walk(root, &from.join(name), false)
        .map_err(RenameError::Failed)?;
    vibe_safefs::ensure_no_follow_walk(root, &to.join(dest), true).map_err(RenameError::Failed)?;
    #[cfg(target_os = "linux")]
    {
        from.retire_directory_noreplace_to(to, name, dest, state)
    }
    #[cfg(windows)]
    {
        from.rename_child_noreplace_to(to, name, dest, state)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        if from
            .inspect_child_state(name)
            .map_err(RenameError::Failed)?
            .as_ref()
            != Some(state)
        {
            return Err(RenameError::SourceChanged {
                path: from.join(name),
                detail: "change directory was replaced".into(),
            });
        }
        if to.child_kind(dest).map_err(RenameError::Failed)?.is_some() {
            return Err(RenameError::Occupied {
                path: to.join(dest),
            });
        }
        std::fs::rename(from.join(name), to.join(dest))
            .map_err(|error| RenameError::Failed(error.into()))
    }
}

/// The closure of the change (PROP-080 CLOSURE-RECORD, PROP-082
/// OPENSPEC-DELTA-IDENTITY): its delta identity, and per operation its pin
/// and the planned digest of its row.
fn closure_record(
    change: &DialectChange,
    source: &DialectSourceRead,
    node: &str,
    plan: &FoldPlan,
) -> ClosureRecord {
    let texts: Vec<(String, String)> = change
        .lowered
        .operations
        .iter()
        .map(|op| {
            let text = match op.class {
                OperationClass::Add | OperationClass::Replace => {
                    vibe_dialect::openspec::patch::block_text(
                        &source.tree,
                        &op.source,
                        op.start_line,
                        op.end_line,
                    )
                    .map(|text| text.trim_end().to_string())
                    .unwrap_or_default()
                }
                _ => String::new(),
            };
            (op.id.clone(), text)
        })
        .collect();
    let items: Vec<DialectPayload<'_>> = change
        .operations
        .iter()
        .map(|op| DialectPayload {
            operation: op,
            payload: texts
                .iter()
                .find(|(id, _)| *id == op.id)
                .map(|(_, text)| text.as_bytes())
                .unwrap_or_default(),
        })
        .collect();
    ClosureRecord {
        change: change.id.clone(),
        delta_identity: dialect_delta_identity(&change.id, &source.coordinate, node, &items),
        operations: change
            .operations
            .iter()
            .map(|op| ClosureOperation {
                id: op.id.clone(),
                target: op.target.clone(),
                base: op.base.as_wire().map(str::to_string),
                result: plan
                    .operations
                    .iter()
                    .find(|row| row.id == op.id)
                    .and_then(|row| row.planned.clone()),
            })
            .collect(),
    }
}

#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#MERGE-GATE");
use super::{
    CHANGE_CHECK_PROTOCOL, ChangeCheck, ChangeCheckRow, ChangeModel, LandingMap, ModelError,
    landing, plan_dialect_fold, plan_fold, read_change_model, read_dialect_changes, read_documents,
    report::list_rows,
};
use vibe_core::manifest::change::{CLOSURE_FILE, ClosureRecord};
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

// Closed changes are historical. Validate the recorded delta rather than replaying
// it against a baseline that later folds may legitimately have replaced.
fn closed_map(project: &Project, model: &ChangeModel, problems: &mut Vec<String>) -> LandingMap {
    let path = vibe_core::machine_json_path(&model.directory.join(CLOSURE_FILE));
    let closure = project
        .read_source_bytes(&path)
        .ok()
        .flatten()
        .and_then(|b| ClosureRecord::parse_str(std::str::from_utf8(&b).ok()?).ok());
    let valid = closure.is_some_and(|c| {
        c.change == model.id
            && c.delta_identity == model.delta_identity
            && c.operations.len() == model.operations.len()
            && c.operations.iter().zip(&model.operations).all(|(a, b)| {
                a.id == b.id && a.target == b.target && a.base.as_deref() == b.base.as_wire()
            })
    });
    if !valid {
        problems.push("invalid closure: recorded operations do not match the delta".into());
    }
    let mut map = Vec::new();
    for op in &model.operations {
        let renamed = op.to_key.as_ref().and_then(|id| {
            op.target
                .split_once('#')
                .map(|(doc, _)| format!("{doc}#{id}"))
        });
        landing::operation(
            &mut map,
            &model.payload,
            &op.id,
            &op.target,
            valid.then_some(renamed.as_deref().unwrap_or(&op.target)),
        );
    }
    landing::reconcile(&mut map, &model.normative_items);
    map
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-091#MERGE-GATE")]
pub fn merge_gate(selected: &SelectedWorkspace, today: &str) -> Result<ChangeCheck, ModelError> {
    let read = read_dialect_changes(selected)?;
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    let mut changes = Vec::new();
    for row in list_rows(selected, &read)? {
        let mut problems = Vec::new();
        if !matches!(row.lifecycle, "closed" | "abandoned") {
            problems.push("open or invalid change: fold and close before integration".into());
        }
        let map = if let Some(mount) = &row.mount {
            read.changes
                .iter()
                .find(|c| c.id == row.id && c.mount == *mount)
                .and_then(|c| plan_dialect_fold(&read, c, false, today))
                .map(|f| f.evaluation.plan.landing_map)
                .ok_or_else(|| ModelError::Unavailable(row.id.clone()))
        } else {
            read_change_model(selected, &row.id).and_then(|model| {
                if row.lifecycle == "abandoned" {
                    let path = vibe_core::machine_json_path(
                        &model.directory.join(super::lifecycle::ABANDONMENT),
                    );
                    let intent = super::change_report(selected, &row.id)?.intent_digest;
                    if project
                        .read_source_bytes(&path)
                        .ok()
                        .flatten()
                        .and_then(|bytes| {
                            serde_json::from_slice::<super::lifecycle::Abandonment>(&bytes).ok()
                        })
                        .is_some_and(|a| {
                            a.change == row.id
                                && !a.reason.trim().is_empty()
                                && a.delta_identity == model.delta_identity
                                && a.intent_digest == intent
                        })
                    {
                        return Ok(Vec::new());
                    }
                    problems.push("stale abandonment: change inputs no longer match".into());
                }
                if row.lifecycle == "closed" {
                    return Ok(closed_map(&project, &model, &mut problems));
                }
                let docs = read_documents(selected, &model)?;
                Ok(plan_fold(&model, &docs, false).plan.landing_map)
            })
        };
        match map {
            Ok(entries) => {
                for entry in entries {
                    if entry.address.is_none() {
                        problems.push(format!("unlanded-item: {}", entry.item));
                    }
                }
            }
            Err(error) => problems.push(error.to_string()),
        }
        changes.push(ChangeCheckRow {
            id: row.id,
            mount: row.mount,
            passed: problems.is_empty(),
            problems,
            target_ref: None,
            target_oid: None,
            origin_freshness: None,
            freshness: None,
            operations: Vec::new(),
            diagnostics: Vec::new(),
        });
    }
    Ok(ChangeCheck {
        protocol: CHANGE_CHECK_PROTOCOL,
        passed: changes.iter().all(|row| row.passed),
        changes,
    })
}

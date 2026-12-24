#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#MERGE-GATE");
use super::{
    CHANGE_CHECK_PROTOCOL, ChangeCheck, ChangeCheckRow, ModelError, plan_dialect_fold, plan_fold,
    read_change_model, read_dialect_changes, read_documents, report::list_rows,
};
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#MERGE-GATE")]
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
        // list_rows already verified the closure syntax and change id. Landing
        // is enforced at fold and close, not by replaying historical prose.
        let map = if row.lifecycle == "closed" {
            Ok(Vec::new())
        } else if let Some(mount) = &row.mount {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::{
        close_change,
        documents_cases::{ADDR, ID, SESSION, project},
    };
    use std::fs;

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#MERGE-GATE")]
    fn closure_is_history_but_invalid_records_expose_all_missing_landings() {
        let root = project("schema = 1\n", &[], SESSION);
        let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
        let report = close_change(&selected, ID).unwrap();
        let closure = root.path().join(report.path.unwrap());
        let dir = closure.parent().unwrap();
        fs::write(
            dir.join("intent.md"),
            format!("Context: {ADDR}#FIRST and {ADDR}#SECOND"),
        )
        .unwrap();
        let gate = || merge_gate(&selected, "2026-12-24").unwrap();
        assert!(gate().passed);
        let record = fs::read_to_string(&closure).unwrap();
        fs::write(
            &closure,
            record.replace(ID, "chg-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        )
        .unwrap();
        let invalid = gate();
        assert!(!invalid.passed);
        let problems = invalid.changes[0].problems.join("\n");
        assert!(
            problems.contains("FIRST") && problems.contains("SECOND"),
            "{problems}"
        );
        fs::write(&closure, "invalid closure").unwrap();
        assert!(!gate().passed);
    }
}

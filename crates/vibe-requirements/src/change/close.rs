#![deny(unsafe_code)]
//! Closing a change: record that every operation is applied (PROP-080 section 7).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");

use super::{
    DialectChange, DialectChanges, FoldOutcome, ModelError, OperationOutcome, apply_dialect_fold,
    freshness::already_applied, model::split_address, plan_dialect_fold, read_change_model,
    read_documents,
};
use vibe_core::manifest::change::{CLOSURE_FILE, ClosureOperation, ClosureRecord};
use vibe_dialect::diagnostic::NOT_APPLIED;
use vibe_dialect::{Diagnostic, Severity};
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

pub const CLOSE_PROTOCOL: &str = "vibe-change-close/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CloseOutcome {
    Closed,
    Abandoned,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-REPORT")]
pub struct CloseReport {
    pub protocol: &'static str,
    pub change: String,
    pub outcome: CloseOutcome,
    pub path: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Record the current results only if every operation is already applied.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
pub fn close_change(selected: &SelectedWorkspace, id: &str) -> Result<CloseReport, ModelError> {
    let model = read_change_model(selected, id)?;
    let docs = read_documents(selected, &model)?;
    let mut diagnostics: Vec<_> = model
        .operations
        .iter()
        .filter(|op| !already_applied(op, &model, &docs))
        .map(|op| Diagnostic {
            severity: Severity::Error,
            code: NOT_APPLIED,
            message: "this operation is not applied".into(),
            file: split_address(&op.target)
                .and_then(|(path, _)| docs.get(&path))
                .map(|d| d.path.clone()),
            start_line: None,
            end_line: None,
            address: Some(op.target.clone()),
            fix: Some("run vibe change apply first".into()),
        })
        .collect();
    if !model.normative_items.is_empty() {
        diagnostics.extend(
            super::plan_fold(&model, &docs, true)
                .plan
                .diagnostics
                .into_iter()
                .filter(|d| d.code == "unlanded-item"),
        );
    }
    if !diagnostics.is_empty() {
        return Ok(CloseReport {
            protocol: CLOSE_PROTOCOL,
            change: model.id,
            outcome: CloseOutcome::Refused,
            path: None,
            diagnostics,
        });
    }

    let operations = model
        .operations
        .into_iter()
        .map(|op| ClosureOperation {
            base: op.base.as_wire().map(String::from),
            result: docs.section(&op.target).map(vibe_specdoc::unit_digest),
            id: op.id,
            target: op.target,
        })
        .collect();
    let record = ClosureRecord {
        change: model.id,
        delta_identity: model.delta_identity,
        operations,
    };
    let path = vibe_core::machine_json_path(&model.directory.join(CLOSURE_FILE));
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable(path.clone()))?;
    project
        .write_atomic(&path, record.render().as_bytes())
        .map_err(|_| ModelError::Unavailable(path.clone()))?;
    Ok(CloseReport {
        protocol: CLOSE_PROTOCOL,
        change: record.change,
        outcome: CloseOutcome::Closed,
        path: Some(path),
        diagnostics,
    })
}

/// `vibe change close` for an open change of a dialect source (PROP-082
/// CLOSE-FOR-OPENSPEC): when every operation is already applied, the fold
/// writes `closure.toml` and moves the change to the archive; otherwise each
/// operation that is not applied gets `not-applied` and nothing is written.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
pub fn close_dialect_change(
    selected: &vibe_workspace::SelectedWorkspace,
    read: &DialectChanges,
    change: &DialectChange,
    today: &str,
) -> Result<CloseReport, ModelError> {
    let mut report = CloseReport {
        protocol: CLOSE_PROTOCOL,
        change: change.id.clone(),
        outcome: CloseOutcome::Refused,
        path: None,
        diagnostics: Vec::new(),
    };
    let fold = plan_dialect_fold(read, change, true, today)
        .ok_or_else(|| ModelError::Unavailable(format!("the dialect change {}", change.id)))?;
    if fold.stopped {
        report.diagnostics = fold.evaluation.plan.diagnostics;
        return Ok(report);
    }
    report.diagnostics = fold
        .evaluation
        .plan
        .operations
        .iter()
        .filter(|row| row.outcome != OperationOutcome::AlreadyApplied)
        .map(|row| Diagnostic {
            severity: Severity::Error,
            code: NOT_APPLIED,
            message: "this operation is not applied".to_string(),
            file: split_address(&row.target).and_then(|(document, _)| {
                read.documents
                    .get(&document)
                    .map(|current| current.path.clone())
            }),
            start_line: None,
            end_line: None,
            address: Some(row.target.clone()),
            fix: Some("run vibe change apply first".to_string()),
        })
        .collect();
    if !report.diagnostics.is_empty() {
        return Ok(report);
    }
    let result = apply_dialect_fold(selected, read, change, fold)?;
    report.diagnostics = result
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.severity != Severity::Info)
        .collect();
    if result.outcome == FoldOutcome::Applied {
        report.outcome = CloseOutcome::Closed;
        report.path = result
            .files
            .into_iter()
            .find(|file| file.ends_with(CLOSURE_FILE));
    }
    Ok(report)
}

/// Record explicit withdrawal separately; never certify an unapplied operation.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-091#MERGE-GATE")]
pub fn abandon_change(
    selected: &SelectedWorkspace,
    id: &str,
    reason: &str,
) -> Result<CloseReport, ModelError> {
    let model = read_change_model(selected, id)?;
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    let path = vibe_core::machine_json_path(&model.directory.join(super::lifecycle::ABANDONMENT));
    let closure = vibe_core::machine_json_path(&model.directory.join(CLOSURE_FILE));
    if reason.trim().is_empty()
        || project
            .read_source_bytes(&closure)
            .map_err(|_| ModelError::Unavailable(closure.clone()))?
            .is_some()
    {
        return Err(ModelError::Unavailable(
            "abandonment requires an open change and a nonempty reason".into(),
        ));
    }
    let record = super::lifecycle::Abandonment {
        change: model.id.clone(),
        reason: reason.trim().into(),
        delta_identity: model.delta_identity,
        intent_digest: super::change_report(selected, id)?.intent_digest,
    };
    let bytes =
        serde_json::to_vec_pretty(&record).map_err(|_| ModelError::Unavailable(path.clone()))?;
    project
        .write_atomic(&path, &bytes)
        .map_err(|_| ModelError::Unavailable(path.clone()))?;
    Ok(CloseReport {
        protocol: CLOSE_PROTOCOL,
        change: model.id,
        outcome: CloseOutcome::Abandoned,
        path: Some(path),
        diagnostics: Vec::new(),
    })
}

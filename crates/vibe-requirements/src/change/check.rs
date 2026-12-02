specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE");

use super::drift::origin_rows;
use super::model::{Named, read_declared_model, resolve, split_address};
use super::read::{Declaration, read_declaration};
use super::report::list_rows;
use super::{
    CaptureStatus, DialectChange, DocumentSet, Freshness, ModelError, OperationClass,
    OperationState, change_freshness, dialect_operation_states, operation_states,
    read_dialect_changes, read_documents,
};
use vibe_dialect::Severity;
use vibe_workspace::SelectedWorkspace;

pub const CHANGE_CHECK_PROTOCOL: &str = "vibe-change-check/1";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeCheck {
    pub protocol: &'static str,
    pub passed: bool,
    pub changes: Vec<ChangeCheckRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeCheckRow {
    pub id: String,
    pub passed: bool,
    pub problems: Vec<String>,
    /// A valid local declaration has no origin captures to check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_freshness: Option<&'static str>,
    pub freshness: Option<Freshness>,
    pub operations: Vec<OperationState>,
    /// The mount of the dialect source of a dialect change; absent for a native change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mount: Option<String>,
    /// What the lowering reported for the files of a dialect change (PROP-082
    /// ##CHANGE-ERRORS-STOP-THE-FOLD); an Error fails the row. Absent when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<vibe_dialect::Diagnostic>,
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn checked_operations(
    selected: &SelectedWorkspace,
    declaration: Declaration,
    problems: &mut Vec<String>,
) -> Result<Vec<OperationState>, ModelError> {
    let saved = declaration.read_inputs()?;
    saved.identity_analysis()?;
    for origin in origin_rows(selected, &saved.manifest)? {
        let package = &origin.package;
        if let Some(reason) = problem(origin.manifest.status) {
            problems.push(format!("origin {package} manifest is {reason}"));
        }
        for doc in origin.documents {
            if let Some(reason) = problem(doc.status) {
                problems.push(format!(
                    "origin {package} document {} is {reason}",
                    doc.address
                ));
            }
        }
    }
    let model = read_declared_model(selected, saved.manifest)?;
    let docs = read_documents(selected, &model)?;
    let states = operation_states(&model, &docs);
    if model.manifest.origins().is_empty() {
        for (op, state) in model.operations.iter().zip(&states) {
            if state.already_applied {
                continue;
            }
            if matches!(
                op.class,
                OperationClass::Replace
                    | OperationClass::Retext
                    | OperationClass::Rename
                    | OperationClass::Move
            ) && docs.live_unit(&op.target).is_none()
            {
                problems.push(format!(
                    "operation {} target {} is missing",
                    op.id, op.target
                ));
            }
            // Only add and move declare a destination parent.
            if let Some(parent) = &op.parent {
                let present = split_address(parent).is_some_and(|(document, id)| match id {
                    None => docs.get(&document).is_some(),
                    Some(_) => docs.live_unit(parent).is_some(),
                });
                if !present {
                    problems.push(format!("operation {} parent {parent} is missing", op.id));
                }
            }
        }
    }
    Ok(states)
}

fn problem(status: CaptureStatus) -> Option<&'static str> {
    match status {
        CaptureStatus::Stale => Some("stale"),
        CaptureStatus::Missing => Some("missing"),
        CaptureStatus::Unavailable | CaptureStatus::Matched => None,
    }
}

/// Check the requested changes (or all listed changes) without authenticating origins.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE"
)]
pub fn check_changes(
    selected: &SelectedWorkspace,
    ids: &[String],
) -> Result<ChangeCheck, ModelError> {
    let read = read_dialect_changes(selected)?;
    let mut changes = Vec::new();
    if ids.is_empty() {
        for row in list_rows(selected, &read)? {
            if let Some(mount) = row.mount {
                let change = read
                    .changes
                    .iter()
                    .find(|c| c.mount == mount && c.id == row.id)
                    .ok_or_else(|| ModelError::NoChange {
                        id: format!("{mount}:{}", row.id),
                    })?;
                changes.push(dialect_row(change, &read.documents));
            } else {
                changes.push(native_row(selected, &row.id));
            }
        }
    } else {
        for id in ids {
            changes.push(match resolve(&read, id) {
                Ok(Named::Native(native)) => native_row(selected, native),
                Ok(Named::Dialect(change)) => dialect_row(change, &read.documents),
                Err(error) => ChangeCheckRow {
                    id: id.clone(),
                    passed: false,
                    problems: vec![error.to_string()],
                    origin_freshness: None,
                    freshness: None,
                    operations: Vec::new(),
                    mount: None,
                    diagnostics: Vec::new(),
                },
            });
        }
    }
    Ok(ChangeCheck {
        protocol: CHANGE_CHECK_PROTOCOL,
        passed: changes.iter().all(|row| row.passed),
        changes,
    })
}

fn native_row(selected: &SelectedWorkspace, id: &str) -> ChangeCheckRow {
    let mut problems = Vec::new();
    let mut operations = Vec::new();
    let mut origin_freshness = None;
    match read_declaration(
        &selected.selected_root,
        selected.selected.as_str(),
        None,
        id,
    ) {
        Err(err) => problems.push(err.to_string()),
        Ok(declaration) => {
            origin_freshness = declaration.manifest.origins().is_empty().then_some("none");
            match checked_operations(selected, declaration, &mut problems) {
                Ok(states) => operations = states,
                Err(err) => problems.push(err.to_string()),
            }
        }
    }
    let freshness = (!operations.is_empty()).then(|| change_freshness(&operations));
    if freshness == Some(Freshness::Stale) {
        problems.push("freshness is stale".into());
    }
    ChangeCheckRow {
        id: id.to_owned(),
        passed: problems.is_empty(),
        origin_freshness,
        problems,
        freshness,
        operations,
        mount: None,
        diagnostics: Vec::new(),
    }
}

fn dialect_row(change: &DialectChange, docs: &DocumentSet) -> ChangeCheckRow {
    let operations = dialect_operation_states(change, docs);
    let freshness = (!operations.is_empty()).then(|| change_freshness(&operations));
    let mut problems = Vec::new();
    if freshness == Some(Freshness::Stale) {
        problems.push("freshness is stale".to_string());
    }
    let passed = problems.is_empty()
        && !change
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error);
    ChangeCheckRow {
        id: change.id.clone(),
        passed,
        origin_freshness: None,
        problems,
        freshness,
        operations,
        mount: Some(change.mount.clone()),
        diagnostics: change.diagnostics.clone(),
    }
}

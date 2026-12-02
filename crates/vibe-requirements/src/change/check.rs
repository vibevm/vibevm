specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE");

use super::{
    CaptureStatus, Freshness, ModelError, OperationState, SavedChangeError, change_freshness,
    change_report, list_changes, operation_states, read_change_model, read_documents,
};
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
    pub freshness: Option<Freshness>,
    pub operations: Vec<OperationState>,
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn checked_operations(
    selected: &SelectedWorkspace,
    id: &str,
) -> Result<Vec<OperationState>, ModelError> {
    let model = read_change_model(selected, id)?;
    let docs = read_documents(selected, &model)?;
    Ok(operation_states(&model, &docs))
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
) -> Result<ChangeCheck, SavedChangeError> {
    let listed: Vec<String>;
    let ids = if ids.is_empty() {
        listed = list_changes(selected)?
            .changes
            .into_iter()
            .map(|row| row.id)
            .collect();
        &listed[..]
    } else {
        ids
    };
    let mut changes = Vec::with_capacity(ids.len());
    for id in ids {
        let mut problems = Vec::new();
        let mut operations = Vec::new();
        match change_report(selected, id) {
            Err(err) => problems.push(err.to_string()),
            Ok(report) => {
                for origin in report.origins {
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
                match checked_operations(selected, id) {
                    Ok(states) => operations = states,
                    Err(err) => problems.push(err.to_string()),
                }
            }
        }
        let freshness = (!operations.is_empty()).then(|| change_freshness(&operations));
        if freshness == Some(Freshness::Stale) {
            problems.push("freshness is stale".into());
        }
        changes.push(ChangeCheckRow {
            id: id.clone(),
            passed: problems.is_empty(),
            problems,
            freshness,
            operations,
        });
    }
    Ok(ChangeCheck {
        protocol: CHANGE_CHECK_PROTOCOL,
        passed: changes.iter().all(|row| row.passed),
        changes,
    })
}

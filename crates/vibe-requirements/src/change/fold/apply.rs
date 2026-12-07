//! Publish checked native fold results, then verify the touched units on disk.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE");

use super::{FoldEvaluation, OperationOutcome, preflight, write};
use crate::change::{ChangeModel, DocumentSet, ModelError};
use std::collections::BTreeMap;
use vibe_dialect::Diagnostic;
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

pub const FOLD_RESULT_PROTOCOL: &str = "vibe-fold-result/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FoldOutcome {
    Applied,
    Refused,
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResultOperation {
    pub id: String,
    pub outcome: OperationOutcome,
    pub code: Option<&'static str>,
    pub result: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FoldResult {
    pub protocol: &'static str,
    pub change: String,
    pub outcome: FoldOutcome,
    pub operations: Vec<ResultOperation>,
    pub files: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Write native results only after every output and source has passed preflight.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE")]
pub fn apply_fold(
    selected: &SelectedWorkspace,
    model: &ChangeModel,
    docs: &DocumentSet,
    evaluation: FoldEvaluation,
) -> Result<FoldResult, ModelError> {
    let plan = &evaluation.plan;
    let mut result = write::result_from_plan(plan);
    if plan.refused() {
        return Ok(result);
    }
    let Some(prepared) = evaluation.native_files else {
        return Ok(result);
    };
    let files = prepared.into_files();
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    if files.iter().any(|f| f.old.is_none())
        && crate::change::read_documents(selected, model)? != *docs
    {
        return Err(ModelError::Unavailable(
            "document membership changed after fold preflight".into(),
        ));
    }
    if !write::check_drift(&project, &files, plan, &mut result) {
        return Ok(result);
    }
    if !write::write_in_order(&project, &files)? {
        result.outcome = FoldOutcome::Restored;
        return Ok(result);
    }
    let mut parsed = BTreeMap::new();
    for file in &files {
        let form = docs
            .get(&file.document)
            .map_or(crate::change::DocumentForm::Xml, |s| s.form);
        if let Some(doc) = project
            .read_source_bytes(&file.path)
            .ok()
            .flatten()
            .and_then(|bytes| preflight::parse(&bytes, form))
        {
            parsed.insert(file.document.as_str(), doc);
        }
    }
    if files
        .iter()
        .filter(|f| f.old.is_none())
        .any(|f| parsed.get(f.document.as_str()) != evaluation.documents.get(&f.document))
    {
        write::restore(&project, &files)?;
        result.outcome = FoldOutcome::Restored;
        result
            .diagnostics
            .push(write::mismatch(model.manifest.coordinate(), None, &files));
        return Ok(result);
    }
    let units = files.iter().flat_map(|file| {
        evaluation
            .touched
            .iter()
            .filter(move |unit| unit.document == file.document)
    });
    if let Some(unit) = write::first_mismatch(units, |document| parsed.get(document)) {
        write::restore(&project, &files)?;
        result.outcome = FoldOutcome::Restored;
        result.diagnostics.push(write::mismatch(
            model.manifest.coordinate(),
            Some(unit),
            &files,
        ));
        return Ok(result);
    }
    write::finish_applied(
        &mut result,
        plan,
        files.into_iter().map(|file| file.path).collect(),
    );
    Ok(result)
}

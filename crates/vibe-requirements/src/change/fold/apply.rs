//! Publish checked native fold results, then verify the touched units on disk.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE");

use super::{FoldEvaluation, FoldPlan, OperationOutcome, write};
use crate::change::{ChangeModel, DocumentForm, DocumentSet, ModelError, model::split_address};
use std::collections::BTreeMap;
use vibe_dialect::diagnostic::{FOLD_WOULD_REFORMAT, UNSUPPORTED_TARGET_FORMAT};
use vibe_dialect::{Diagnostic, Severity};
use vibe_safefs::Project;
use vibe_specdoc::doc::SpecDoc;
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

fn wording(code: &str) -> (&'static str, &'static str) {
    match code {
        FOLD_WOULD_REFORMAT => (
            "the document is not byte-stable in its own form",
            "rewrite the document in its canonical form first",
        ),
        UNSUPPORTED_TARGET_FORMAT => (
            "the document form cannot carry the result",
            "convert the document to XML first",
        ),
        _ => unreachable!("only native write codes have wording"),
    }
}

fn diagnostic(code: &'static str, path: &str, address: String) -> Diagnostic {
    let (message, fix) = wording(code);
    Diagnostic {
        severity: Severity::Error,
        code,
        message: message.into(),
        file: Some(path.into()),
        start_line: None,
        end_line: None,
        address: Some(address),
        fix: Some(fix.into()),
    }
}

impl FoldResult {
    fn refuse_files(&mut self, plan: &FoldPlan, failures: &BTreeMap<&str, (&str, &'static str)>) {
        for (row, op) in self.operations.iter_mut().zip(&plan.operations) {
            if row.outcome == OperationOutcome::Apply
                && let Some((doc, _)) = split_address(&op.target)
                && let Some(&(path, code)) = failures.get(doc.as_str())
            {
                row.outcome = OperationOutcome::Refused;
                row.code = Some(code);
                self.diagnostics
                    .push(diagnostic(code, path, op.target.clone()));
            }
        }
    }
}

fn emit(doc: &SpecDoc, form: DocumentForm) -> Vec<u8> {
    match form {
        DocumentForm::Xml => vibe_specdoc::to_xml(doc),
        DocumentForm::Markdown => vibe_specdoc::to_markdown(doc),
    }
    .into_bytes()
}

fn parse(bytes: &[u8], form: DocumentForm) -> Option<SpecDoc> {
    let text = std::str::from_utf8(bytes).ok()?;
    match form {
        DocumentForm::Xml => vibe_specdoc::from_xml(text).ok(),
        DocumentForm::Markdown => vibe_specdoc::from_markdown(text).ok(),
    }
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
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    let mut documents = Vec::new();
    for (key, after) in &evaluation.documents {
        let source = docs
            .get(key)
            .ok_or_else(|| ModelError::Unavailable(key.clone()))?;
        documents.push((source, after));
    }
    documents.sort_by_key(|(source, _)| &source.path);
    let mut files = Vec::new();
    let mut failures = BTreeMap::new();
    for (source, after) in documents {
        // source.doc is the parse of the exact source.bytes retained at observation.
        let code = if emit(&source.doc, source.form) != source.bytes {
            Some(FOLD_WOULD_REFORMAT)
        } else if source.form == DocumentForm::Markdown && vibe_specdoc::has_model_attributes(after)
        {
            Some(UNSUPPORTED_TARGET_FORMAT)
        } else {
            None
        };
        if let Some(code) = code {
            failures.insert(source.document.as_str(), (source.path.as_str(), code));
        } else {
            files.push(write::FileWrite {
                document: source.document.clone(),
                path: source.path.clone(),
                old: Some(source.bytes.clone()),
                new: emit(after, source.form),
            });
        }
    }
    if !failures.is_empty() {
        result.refuse_files(plan, &failures);
        return Ok(result);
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
        if let Some(source) = docs.get(&file.document)
            && let Some(doc) = project
                .read_source_bytes(&file.path)
                .ok()
                .flatten()
                .and_then(|bytes| parse(&bytes, source.form))
        {
            parsed.insert(file.document.as_str(), doc);
        }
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

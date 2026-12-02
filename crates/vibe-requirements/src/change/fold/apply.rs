//! Publish checked native fold results, then verify the touched units on disk.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE");

use super::{FoldEvaluation, FoldPlan, OperationOutcome, TouchedUnit};
use crate::change::{
    ChangeModel, CurrentDocument, DocumentForm, DocumentSet, ModelError,
    model::{find_section, split_address},
};
use std::collections::BTreeMap;
use vibe_dialect::diagnostic::{
    FOLD_WOULD_REFORMAT, POST_VERIFY_MISMATCH, STALE_BASE, UNSUPPORTED_TARGET_FORMAT,
};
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
        STALE_BASE => (
            "the file changed after the fold read it",
            "run vibe change apply again",
        ),
        POST_VERIFY_MISMATCH => (
            "a unit read back after writing does not have the planned digest",
            "report this as a defect; the files were restored",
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
    fn from_plan(plan: &FoldPlan) -> Self {
        Self {
            protocol: FOLD_RESULT_PROTOCOL,
            change: plan.change.clone(),
            outcome: FoldOutcome::Refused,
            operations: plan
                .operations
                .iter()
                .map(|op| ResultOperation {
                    id: op.id.clone(),
                    outcome: op.outcome,
                    code: op.code,
                    result: None,
                })
                .collect(),
            files: Vec::new(),
            diagnostics: plan.diagnostics.clone(),
        }
    }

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

struct Output<'a> {
    source: &'a CurrentDocument,
    bytes: Vec<u8>,
}

fn restore(project: &Project, written: &[Output<'_>]) -> Result<(), ModelError> {
    let mut failed = Vec::new();
    for file in written.iter().rev() {
        let source = file.source;
        if project.write_atomic(&source.path, &source.bytes).is_err()
            && project
                .read_source_bytes(&source.path)
                .ok()
                .flatten()
                .as_ref()
                != Some(&source.bytes)
        {
            failed.push(source.path.as_str());
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(ModelError::Unavailable(format!(
            "fold rollback failed: {}",
            failed.join(", ")
        )))
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]
fn first_mismatch<'a>(
    project: &Project,
    outputs: &[Output<'a>],
    touched: &'a [TouchedUnit],
) -> Option<(&'a CurrentDocument, &'a TouchedUnit)> {
    let mut mismatch = None;
    for output in outputs {
        let source = output.source;
        let doc = project
            .read_source_bytes(&source.path)
            .ok()
            .flatten()
            .and_then(|b| parse(&b, source.form));
        for unit in touched.iter().filter(|u| u.document == source.document) {
            let digest = doc
                .as_ref()
                .and_then(|d| find_section(&d.sections, &unit.id))
                .map(vibe_specdoc::unit_digest);
            if digest.as_ref() != Some(&unit.digest) {
                mismatch.get_or_insert((source, unit));
            }
        }
    }
    mismatch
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
    let mut result = FoldResult::from_plan(plan);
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
    let mut outputs = Vec::new();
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
            outputs.push(Output {
                source,
                bytes: emit(after, source.form),
            });
        }
    }
    if failures.is_empty() {
        for output in &outputs {
            let source = output.source;
            if project
                .read_source_bytes(&source.path)
                .ok()
                .flatten()
                .as_ref()
                != Some(&source.bytes)
            {
                failures.insert(source.document.as_str(), (source.path.as_str(), STALE_BASE));
            }
        }
    }
    if !failures.is_empty() {
        result.refuse_files(plan, &failures);
        return Ok(result);
    }
    for (index, output) in outputs.iter().enumerate() {
        if let Err(error) = project.write_atomic(&output.source.path, &output.bytes) {
            // Errors after rename can leave the attempted file visible too.
            let end = if error.stage == vibe_safefs::PublishStage::PossiblyPublished {
                index + 1
            } else {
                index
            };
            restore(&project, &outputs[..end])?;
            result.outcome = FoldOutcome::Restored;
            return Ok(result);
        }
    }
    if let Some((source, unit)) = first_mismatch(&project, &outputs, &evaluation.touched) {
        restore(&project, &outputs)?;
        result.outcome = FoldOutcome::Restored;
        result.diagnostics.push(diagnostic(
            POST_VERIFY_MISMATCH,
            &source.path,
            format!(
                "spec://{}/{}#{}",
                model.manifest.coordinate(),
                unit.document,
                unit.id
            ),
        ));
        return Ok(result);
    }
    result.outcome = FoldOutcome::Applied;
    result.files = outputs.into_iter().map(|o| o.source.path.clone()).collect();
    for (row, op) in result.operations.iter_mut().zip(&plan.operations) {
        if row.outcome == OperationOutcome::Apply {
            row.outcome = OperationOutcome::Applied;
            row.result.clone_from(&op.planned);
        }
    }
    Ok(result)
}

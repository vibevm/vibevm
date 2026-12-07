//! The write half of every fold, native or dialect (PROP-080 FOLD-INPUT-DRIFT,
//! FOLD-WRITE-ORDER, FOLD-POST-VERIFY, FOLD-RESULT-REPORT): the result as the
//! plan leaves it, the drift check, the ordered write and its restore, the
//! comparison after writing and the rows of an applied fold. `apply_fold` and
//! `apply_dialect_fold` call these functions; no second copy of them exists.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER");

use vibe_dialect::diagnostic::{POST_VERIFY_MISMATCH, STALE_BASE};
use vibe_dialect::{Diagnostic, Severity};
use vibe_safefs::Project;
use vibe_specdoc::doc::SpecDoc;

use super::apply::{FOLD_RESULT_PROTOCOL, FoldOutcome, FoldResult, ResultOperation};
use super::plan::TouchedUnit;
use super::report::{FoldPlan, OperationOutcome};
use crate::change::ModelError;
use crate::change::model::{find_section, split_address};

/// One file a fold writes: the document it holds (the key of the document
/// set, such as `common/SESSION` or `openspec/session`), its path relative to
/// the node root, the bytes step 1 read (`None` for a file the fold creates)
/// and its new bytes.
#[derive(Debug, Clone)]
pub(crate) struct FileWrite {
    pub(crate) document: String,
    pub(crate) path: String,
    pub(crate) old: Option<Vec<u8>>,
    pub(crate) new: Vec<u8>,
}

/// The result as the plan leaves it: one row per plan row with its outcome
/// and code and no result, no file, the plan's diagnostics, and the outcome
/// `refused` (PROP-080 FOLD-RESULT-REPORT).
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-RESULT-REPORT")]
pub(crate) fn result_from_plan(plan: &FoldPlan) -> FoldResult {
    FoldResult {
        protocol: FOLD_RESULT_PROTOCOL,
        change: plan.change.clone(),
        outcome: FoldOutcome::Refused,
        operations: plan
            .operations
            .iter()
            .map(|row| ResultOperation {
                id: row.id.clone(),
                outcome: row.outcome,
                code: row.code,
                result: None,
            })
            .collect(),
        files: Vec::new(),
        diagnostics: plan.diagnostics.clone(),
    }
}

/// PROP-080 FOLD-INPUT-DRIFT, directly before the first write: each file is
/// read once more. A file whose read does not give exactly `old` (a failed
/// read counts as a change, and so does a file that appeared where the fold
/// creates one) has drifted. Every row of `result` that is still `apply` and
/// whose target lies in a drifted document is refused with `stale-base`, in
/// fold order, each with one Error diagnostic. True when nothing drifted.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-INPUT-DRIFT")]
pub(crate) fn check_drift(
    project: &Project,
    files: &[FileWrite],
    plan: &FoldPlan,
    result: &mut FoldResult,
) -> bool {
    let drifted: Vec<&FileWrite> = files
        .iter()
        .filter(|file| {
            !project
                .read_source_bytes(&file.path)
                .is_ok_and(|bytes| bytes == file.old)
        })
        .collect();
    for (row, out) in plan.operations.iter().zip(result.operations.iter_mut()) {
        let Some(file) = split_address(&row.target)
            .and_then(|(document, _)| drifted.iter().find(|file| file.document == document))
        else {
            continue;
        };
        if out.outcome != OperationOutcome::Apply {
            continue;
        }
        out.outcome = OperationOutcome::Refused;
        out.code = Some(STALE_BASE);
        result.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: STALE_BASE,
            message: "the file changed after the fold read it".to_string(),
            file: Some(file.path.clone()),
            start_line: None,
            end_line: None,
            address: Some(row.target.clone()),
            fix: Some("run vibe change apply again".to_string()),
        });
    }
    drifted.is_empty()
}

/// PROP-080 FOLD-WRITE-ORDER: write the files one after another, in the
/// order given (callers sort them by path). When a write fails, every file
/// already written is put back and the answer is false.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER")]
pub(crate) fn write_in_order(project: &Project, files: &[FileWrite]) -> Result<bool, ModelError> {
    for (written, file) in files.iter().enumerate() {
        if file.old.is_none() {
            let publish = || -> Result<(), ModelError> {
                let (parent, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
                let parts: Vec<_> = parent.split('/').filter(|p| !p.is_empty()).collect();
                let dir = project
                    .dir(&parts, true)
                    .map_err(|e| ModelError::Unavailable(e.to_string()))?;
                let mut stage = project
                    .prepare_in(&dir, name, &file.new, None)
                    .map_err(|e| ModelError::Unavailable(e.to_string()))?;
                match stage.commit_new() {
                    Ok(_) => Ok(()),
                    Err(vibe_safefs::CommitFailure::Published {
                        mut receipt,
                        source,
                    }) => {
                        receipt
                            .undo_under_guard(project)
                            .map_err(|e| ModelError::Unavailable(e.to_string()))?;
                        Err(ModelError::Unavailable(source.to_string()))
                    }
                    Err(e) => Err(ModelError::Unavailable(e.to_string())),
                }
            };
            if publish().is_err() {
                restore(project, &files[..written])?;
                return Ok(false);
            }
            continue;
        }
        if let Err(error) = project.write_atomic(&file.path, &file.new) {
            // A failure after publication may have changed the attempted file as well.
            let end =
                written + usize::from(error.stage == vibe_safefs::PublishStage::PossiblyPublished);
            restore(project, &files[..end])?;
            return Ok(false);
        }
    }
    Ok(true)
}

/// Restore old bytes or remove newly created files, in reverse write order.
/// If a restore fails, check whether the intended state was nevertheless reached.
pub(crate) fn restore(project: &Project, files: &[FileWrite]) -> Result<(), ModelError> {
    let mut failed = Vec::new();
    for file in files.iter().rev() {
        let restored = match &file.old {
            Some(old) => project.write_atomic(&file.path, old).is_ok(),
            None => project.remove_file(&file.path).is_ok(),
        };
        if !restored
            && !project
                .read_source_bytes(&file.path)
                .is_ok_and(|bytes| bytes == file.old)
        {
            failed.push(file.path.as_str());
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

/// PROP-080 FOLD-POST-VERIFY: the first of `units` whose section in the
/// document read back after writing is missing or has another unit digest.
/// `read_back` gives the document read back for a document key, or `None`
/// when it could not be read or parsed.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]
pub(crate) fn first_mismatch<'a, 'b>(
    units: impl IntoIterator<Item = &'a TouchedUnit>,
    read_back: impl Fn(&str) -> Option<&'b SpecDoc>,
) -> Option<&'a TouchedUnit> {
    units.into_iter().find(|unit| {
        read_back(&unit.document)
            .and_then(|doc| find_section(&doc.sections, &unit.id))
            .is_none_or(|section| vibe_specdoc::unit_digest(section) != unit.digest)
    })
}

/// The `post-verify-mismatch` diagnostic of PROP-080 FOLD-POST-VERIFY for
/// `unit`, or for no unit when nothing could be read back; its `file` is the
/// path of the written file that holds the unit's document.
pub(crate) fn mismatch(
    coordinate: &str,
    unit: Option<&TouchedUnit>,
    files: &[FileWrite],
) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code: POST_VERIFY_MISMATCH,
        message: "a unit read back after writing does not have the planned digest".to_string(),
        file: unit
            .and_then(|unit| files.iter().find(|file| file.document == unit.document))
            .map(|file| file.path.clone()),
        start_line: None,
        end_line: None,
        address: unit.map(|unit| format!("spec://{coordinate}/{}#{}", unit.document, unit.id)),
        fix: Some("report this as a defect; the files were restored".to_string()),
    }
}

/// An applied fold (PROP-080 FOLD-RESULT-REPORT): every row that is still
/// `apply` becomes `applied` with its planned digest as `result`, `files` is
/// `written` in ascending byte order, and the outcome is `applied`.
pub(crate) fn finish_applied(result: &mut FoldResult, plan: &FoldPlan, mut written: Vec<String>) {
    for (row, out) in plan.operations.iter().zip(result.operations.iter_mut()) {
        if out.outcome == OperationOutcome::Apply {
            out.outcome = OperationOutcome::Applied;
            out.result = row.planned.clone();
        }
    }
    written.sort();
    result.files = written;
    result.outcome = FoldOutcome::Applied;
}

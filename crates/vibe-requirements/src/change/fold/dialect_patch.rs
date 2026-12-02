//! The patch of a dialect change and its check in memory (PROP-081
//! #PATCH-POST-VERIFY, #TEXT-EDIT-RULES; PROP-082 #FOLD-PLANNED-RULES): the
//! edits of the edition's backend are applied and lowered before anything
//! is written.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY");

use vibe_dialect::diagnostic::{
    DUPLICATE_KEY, INVALID_TEXT_EDIT, POST_VERIFY_MISMATCH, UNIT_RULE_VIOLATED,
    UNSUPPORTED_TARGET_FORMAT,
};
use vibe_dialect::{Diagnostic, PlannedDigest, Severity};

use super::dialect::{DialectFold, node_path};
use super::report::OperationOutcome;
use crate::change::model::split_address;
use crate::change::{DialectChange, DialectChanges};

/// Patch the open dialect change `change` of `read` in memory and check the result.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
pub(crate) fn patch_fold(read: &DialectChanges, change: &DialectChange, fold: &mut DialectFold) {
    fold.edits.clear();
    fold.edited = None;
    let Some(source) = read.source_of(change) else {
        return;
    };
    let (Some(backend), Some(recipe)) = (
        vibe_dialect::patch_backend(&change.dialect, &change.edition),
        vibe_dialect::recipe(&change.dialect, &change.edition),
    ) else {
        return;
    };
    let prefix = format!("{}/", change.mount);
    let mut planned = Vec::new();
    let mut digests = Vec::new();
    for row in fold
        .evaluation
        .plan
        .operations
        .iter()
        .filter(|row| row.outcome == OperationOutcome::Apply)
    {
        let Some(lowered) = change.lowered.operations.iter().find(|op| op.id == row.id) else {
            continue;
        };
        planned.push(vibe_dialect::PlannedOperation {
            id: lowered.id.clone(),
            class: lowered.class,
            document: lowered.document.clone(),
            target: lowered.target.clone(),
            parent: lowered.parent.clone(),
            to_key: lowered.to_key.clone(),
            reason: lowered.reason.clone(),
            heir: lowered.heir.clone(),
            payload: lowered.payload.clone(),
            source: lowered.source.clone(),
            start_line: lowered.start_line,
            end_line: lowered.end_line,
        });
        let address = match row.class {
            "rename" => row.renamed_to.as_deref(),
            "remove" => None,
            _ => Some(row.target.as_str()),
        };
        if let Some((document, Some(id))) = address.and_then(split_address)
            && let Some(unit) = fold
                .evaluation
                .touched
                .iter()
                .find(|unit| unit.document == document && unit.id == id)
        {
            digests.push(PlannedDigest {
                document: document
                    .strip_prefix(&prefix)
                    .unwrap_or(&document)
                    .to_string(),
                id,
                digest: unit.digest.clone(),
            });
        }
    }
    let edits = match backend.plan(&source.tree, &planned) {
        Ok(edits) => edits,
        Err(found) => {
            for diagnostic in &found {
                refuse(
                    fold,
                    &prefix,
                    diagnostic.file.as_deref(),
                    UNSUPPORTED_TARGET_FORMAT,
                );
            }
            record(fold, &source.directory, found);
            return;
        }
    };
    let verification = match vibe_dialect::verify_patch(
        recipe,
        &source.tree,
        &source.lowered,
        &edits,
        &planned,
        &digests,
    ) {
        Ok(verification) => verification,
        Err(found) => {
            for diagnostic in &found {
                refuse(fold, &prefix, diagnostic.file.as_deref(), INVALID_TEXT_EDIT);
            }
            record(fold, &source.directory, found);
            return;
        }
    };
    for mismatch in &verification.mismatches {
        refuse(
            fold,
            &prefix,
            mismatch.file.as_deref(),
            POST_VERIFY_MISMATCH,
        );
    }
    record(fold, &source.directory, verification.mismatches.clone());
    let written: Vec<&str> = edits.iter().map(|edit| edit.path.as_str()).collect();
    let rules: Vec<Diagnostic> = verification
        .lowered
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.severity == Severity::Error
                && diagnostic
                    .file
                    .as_deref()
                    .is_some_and(|file| written.contains(&file))
        })
        .cloned()
        .collect();
    for rule in &rules {
        let code = if rule.code == DUPLICATE_KEY {
            DUPLICATE_KEY
        } else {
            UNIT_RULE_VIOLATED
        };
        refuse(fold, &prefix, rule.file.as_deref(), code);
    }
    record(fold, &source.directory, rules);
    if !fold.evaluation.plan.refused() {
        fold.edits = edits;
        fold.edited = Some(verification.edited);
    }
}

/// Refuse with `code` every `apply` row whose target lies in the capability
/// spec `file` (a path below the declared directory), or every `apply` row
/// when `file` is no capability spec.
fn refuse(fold: &mut DialectFold, prefix: &str, file: Option<&str>, code: &'static str) {
    let capability = file
        .and_then(|file| file.strip_prefix("specs/"))
        .and_then(|rest| rest.strip_suffix("/spec.md"));
    for row in &mut fold.evaluation.plan.operations {
        if row.outcome != OperationOutcome::Apply {
            continue;
        }
        let hit = match capability {
            None => true,
            Some(capability) => split_address(&row.target)
                .is_some_and(|(document, _)| document.strip_prefix(prefix) == Some(capability)),
        };
        if hit {
            row.outcome = OperationOutcome::Refused;
            row.code = Some(code);
            row.planned = None;
        }
    }
}

/// Add diagnostics of the check to the plan, each file as a node path.
fn record(fold: &mut DialectFold, directory: &str, diagnostics: Vec<Diagnostic>) {
    for diagnostic in diagnostics {
        let file = diagnostic
            .file
            .as_deref()
            .map(|file| node_path(directory, file));
        fold.evaluation
            .plan
            .diagnostics
            .push(Diagnostic { file, ..diagnostic });
    }
}

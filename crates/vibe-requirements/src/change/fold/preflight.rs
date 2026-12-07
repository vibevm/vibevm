//! Check the held native or dialect documents before exposing a plan or publishing its bytes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW");

use super::dialect::DialectFold;
use super::write::FileWrite;
use super::{FoldEvaluation, OperationOutcome};
use crate::change::{
    CurrentDocument, DialectChange, DialectChanges, DocumentForm, DocumentSet, model::split_address,
};
use std::collections::BTreeMap;
use vibe_dialect::diagnostic::{FOLD_WOULD_REFORMAT, UNSUPPORTED_TARGET_FORMAT};
use vibe_dialect::{Diagnostic, Severity};
use vibe_specdoc::doc::SpecDoc;

/// The writer's verdict on the planned documents, separate from the plan wire format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WritablePreview {
    CheckedOk,
    CheckedRefused,
    UncheckedRefusedPlan,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW")]
pub(super) fn dialect(read: &DialectChanges, change: &DialectChange, fold: &mut DialectFold) {
    if fold.stopped || fold.evaluation.plan.refused() {
        return;
    }
    super::patch_fold(read, change, fold);
    fold.evaluation.writable_preview = if fold.edited.is_some() {
        WritablePreview::CheckedOk
    } else {
        WritablePreview::CheckedRefused
    };
}

/// A complete batch prepared against one native observation, in publication order.
#[derive(Debug, Clone)]
pub(super) struct PreparedNative(Vec<FileWrite>);

impl PreparedNative {
    pub(super) fn into_files(self) -> Vec<FileWrite> {
        self.0
    }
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

fn diagnostic(code: &'static str, path: Option<&str>, address: String) -> Diagnostic {
    let (message, fix) = wording(code);
    Diagnostic {
        severity: Severity::Error,
        code,
        message: message.into(),
        file: path.map(str::to_owned),
        start_line: None,
        end_line: None,
        address: Some(address),
        fix: Some(fix.into()),
    }
}

fn emit(doc: &SpecDoc, form: DocumentForm) -> Vec<u8> {
    match form {
        DocumentForm::Xml => vibe_specdoc::to_xml(doc),
        DocumentForm::Markdown => vibe_specdoc::to_markdown(doc),
    }
    .into_bytes()
}

pub(super) fn parse(bytes: &[u8], form: DocumentForm) -> Option<SpecDoc> {
    let text = std::str::from_utf8(bytes).ok()?;
    match form {
        DocumentForm::Xml => vibe_specdoc::from_xml(text).ok(),
        DocumentForm::Markdown => vibe_specdoc::from_markdown(text).ok(),
    }
}

fn prepare(source: &CurrentDocument, after: &SpecDoc) -> Result<FileWrite, &'static str> {
    if emit(&source.doc, source.form) != source.bytes {
        return Err(FOLD_WOULD_REFORMAT);
    }
    let new = emit(after, source.form);
    if parse(&new, source.form).as_ref() != Some(after) {
        return Err(UNSUPPORTED_TARGET_FORMAT);
    }
    Ok(FileWrite {
        document: source.document.clone(),
        path: source.path.clone(),
        old: Some(source.bytes.clone()),
        new,
    })
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW")]
pub(super) fn native(e: &mut FoldEvaluation, docs: &DocumentSet) {
    if e.plan.refused() {
        return;
    }
    let mut files = Vec::new();
    let mut documents = Vec::new();
    let mut failures = BTreeMap::new();
    for (key, after) in &e.documents {
        if let Some(source) = docs.get(key) {
            documents.push((source, after));
        } else if e.plan.operations.iter().any(|r| {
            r.class == "add-doc"
                && r.outcome == OperationOutcome::Apply
                && split_address(&r.target).is_some_and(|(d, _)| d == *key)
        }) && let Ok(path) = crate::change::model::creation_path(key)
        {
            files.push(FileWrite {
                document: key.clone(),
                path,
                old: None,
                new: emit(after, DocumentForm::Xml),
            });
        } else {
            failures.insert(key.as_str(), (None, UNSUPPORTED_TARGET_FORMAT));
        }
    }
    documents.sort_by_key(|(source, _)| &source.path);
    for (source, after) in documents {
        match prepare(source, after) {
            Ok(file) => files.push(file),
            Err(code) => {
                failures.insert(source.document.as_str(), (Some(source.path.as_str()), code));
            }
        }
    }
    if failures.is_empty() {
        files.sort_by(|a, b| a.path.cmp(&b.path));
        e.native_files = Some(PreparedNative(files));
        e.writable_preview = WritablePreview::CheckedOk;
        return;
    }
    e.native_files = None;
    e.writable_preview = WritablePreview::CheckedRefused;
    for row in &mut e.plan.operations {
        if row.outcome == OperationOutcome::Apply
            && let Some((doc, _)) = split_address(&row.target)
            && let Some(&(path, code)) = failures.get(doc.as_str())
        {
            row.outcome = OperationOutcome::Refused;
            row.code = Some(code);
            row.planned = None;
            let mut d = diagnostic(code, path, row.target.clone());
            if code == FOLD_WOULD_REFORMAT
                && let Some(source) = docs.get(&doc)
            {
                let canonical = emit(&source.doc, source.form);
                let mut a = source.bytes.split_inclusive(|b| *b == 10);
                let mut b = canonical.split_inclusive(|b| *b == 10);
                for n in 1.. {
                    let (old, new) = (a.next(), b.next());
                    if old != new {
                        let context = |s: Option<&[u8]>| {
                            s.map_or_else(
                                || "<EOF>".into(),
                                |s| {
                                    String::from_utf8_lossy(s)
                                        .chars()
                                        .take(100)
                                        .collect::<String>()
                                        .escape_debug()
                                        .to_string()
                                },
                            )
                        };
                        d.message = format!(
                            "first difference: source `{}`, canonical `{}`",
                            context(old),
                            context(new)
                        );
                        d.start_line = Some(n);
                        d.end_line = Some(n);
                        break;
                    }
                    if old.is_none() {
                        break;
                    }
                }
            }
            e.plan.diagnostics.push(d);
        }
    }
}

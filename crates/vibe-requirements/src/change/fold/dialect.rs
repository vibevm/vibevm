#![deny(unsafe_code)]
//! The fold of a dialect change (PROP-082 section 9): its current documents,
//! its planned documents with the edition's tombstones, and when it cannot
//! be folded at all.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS");

use vibe_dialect::diagnostic::{OPENSPEC_REMOVE_ABSENT_BASELINE, UNSUPPORTED_TARGET_FORMAT};
use vibe_dialect::{Diagnostic, LoweredChange, Severity, SourceTree, Space, TextEdit};
use vibe_specdoc::doc::SpecDoc;

use super::input::FoldInput;
use super::plan::{FoldEvaluation, plan_input};
use super::preflight::WritablePreview;
use super::report::{FOLD_PLAN_PROTOCOL, FoldPlan};
use crate::change::model::is_tombstone;
use crate::change::{
    CurrentDocument, DialectChange, DialectChanges, DialectSourceRead, DocumentForm, DocumentSet,
    Freshness,
};

/// The planned fold of one open dialect change.
#[derive(Debug, Clone)]
pub struct DialectFold {
    /// The plan, the planned documents and the planned digests of the touched units.
    pub evaluation: FoldEvaluation,
    /// The name of the change's directory below `changes/archive/`.
    pub archive: String,
    /// True when the change cannot be folded at all; the plan then lists no operation.
    pub stopped: bool,
    /// The text edits of the patch backend (POLY-WRITEBACK-APPLY-3); empty until then.
    pub edits: Vec<TextEdit>,
    /// The source tree after the edits, when they passed every check in memory.
    pub edited: Option<SourceTree>,
}

/// The archive name of a change: the name itself when it starts with a
/// `YYYY-MM-DD-` date, otherwise `<today>-<name>` (PROP-082 ARCHIVE-MOVE).
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]
pub fn archive_name(name: &str, today: &str) -> String {
    let dated = name.get(..11).is_some_and(|prefix| {
        prefix.char_indices().all(|(index, c)| match index {
            4 | 7 | 10 => c == '-',
            _ => c.is_ascii_digit(),
        })
    });
    if dated {
        name.to_string()
    } else {
        format!("{today}-{name}")
    }
}

/// Plan the fold of the open dialect change that `resolve` named in `read`;
/// `None` only when `change` was not read with `read` (no row of it has
/// the change's mount).
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS"
)]
pub fn plan_dialect_fold(
    read: &DialectChanges,
    change: &DialectChange,
    allow_unpinned: bool,
    today: &str,
) -> Option<DialectFold> {
    let source = read.source_of(change)?;
    let archive = archive_name(&change.id, today);
    let errors: Vec<Diagnostic> = change
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Some(stopped(change, archive, errors));
    }
    if vibe_dialect::patch_backend(&change.dialect, &change.edition).is_none() {
        let reason = Diagnostic {
            severity: Severity::Error,
            code: UNSUPPORTED_TARGET_FORMAT,
            message: format!(
                "the dialect edition `{}/{}` has no patch backend, so its changes are not folded",
                change.dialect, change.edition
            ),
            file: Some(change.directory.clone()),
            start_line: None,
            end_line: None,
            address: None,
            fix: None,
        };
        return Some(stopped(change, archive, vec![reason]));
    }
    let docs = with_skeletons(read, change, source);
    let closed = closed_changes(change, source, &archive);
    let prefix = format!("{}/", change.mount);
    let finish = |key: &str, doc: &mut SpecDoc| {
        if let Some(capability) = key.strip_prefix(&prefix) {
            strip_tombstones(doc);
            let fates = vibe_dialect::openspec::archive::fates(capability, &closed);
            vibe_dialect::openspec::archive::add_tombstones(doc, &fates);
        }
    };
    let input = FoldInput {
        finish: Some(&finish),
        ..FoldInput::dialect(change)
    };
    let mut evaluation = plan_input(input, &docs, allow_unpinned);
    if change.dialect == "openspec" && change.edition == "2.2" {
        // The qualified operations follow lowering order, not the planner's fold order.
        for (lowered, operation) in change.lowered.operations.iter().zip(&change.operations) {
            if lowered.class != crate::change::OperationClass::Remove {
                continue;
            }
            let baseline = format!("specs/{}/spec.md", lowered.document);
            if !source.tree.files.iter().any(|file| file.path == baseline) {
                evaluation.plan.diagnostics.push(Diagnostic {
                    severity: Severity::Info,
                    code: OPENSPEC_REMOVE_ABSENT_BASELINE,
                    message: format!("capability `{}` has no baseline, so this removal has nothing to delete here; upstream archive behavior can differ", lowered.document),
                    file: Some(node_path(&source.directory, &lowered.source)),
                    start_line: None,
                    end_line: None,
                    address: Some(operation.target.clone()),
                    fix: None,
                });
            }
        }
    }
    let mut fold = DialectFold {
        evaluation,
        archive,
        stopped: false,
        edits: Vec::new(),
        edited: None,
    };
    super::preflight::dialect(read, change, &mut fold);
    super::addresses::project(&mut fold.evaluation, &docs);
    let mut items = std::collections::BTreeSet::new();
    let prefix = format!("{}/", change.lowered.directory);
    for file in &source.tree.files {
        if matches!(
            file.path.strip_prefix(&prefix),
            Some("intent.md" | "acceptance.md" | "delta.md")
        ) {
            crate::change::landing::extract(&String::from_utf8_lossy(&file.bytes), &mut items);
        }
    }
    crate::change::landing::populate(&mut fold.evaluation.plan, &change.payload, &items);
    if fold.evaluation.plan.refused()
        && fold.evaluation.writable_preview == WritablePreview::CheckedOk
    {
        fold.evaluation.writable_preview = WritablePreview::CheckedRefused;
    }
    Some(fold)
}

fn stopped(change: &DialectChange, archive: String, diagnostics: Vec<Diagnostic>) -> DialectFold {
    DialectFold {
        evaluation: FoldEvaluation {
            plan: FoldPlan {
                protocol: FOLD_PLAN_PROTOCOL,
                change: change.id.clone(),
                freshness: Freshness::Unknown,
                operations: Vec::new(),
                landing_map: change
                    .operations
                    .iter()
                    .map(|op| crate::change::LandingEntry {
                        item: op.target.clone(),
                        operation: Some(op.id.clone()),
                        address: None,
                    })
                    .collect(),
                would_drop: Vec::new(),
                diagnostics,
            },
            writable_preview: WritablePreview::UncheckedRefusedPlan,
            native_files: None,
            views: Default::default(),
            documents: Default::default(),
            touched: Vec::new(),
            affected_addresses: Vec::new(),
            new_addresses: Vec::new(),
        },
        archive,
        stopped: true,
        edits: Vec::new(),
        edited: None,
    }
}

/// The node path of `file`, a path below the declared directory `directory`.
pub(super) fn node_path(directory: &str, file: &str) -> String {
    if directory == "." {
        file.to_string()
    } else {
        format!("{directory}/{file}")
    }
}

/// The current documents with a skeleton for every capability that a delta
/// spec names and that has no capability spec (PROP-082 FOLD-CURRENT-DOCUMENTS).
fn with_skeletons(
    read: &DialectChanges,
    change: &DialectChange,
    source: &DialectSourceRead,
) -> DocumentSet {
    let mut docs = read.documents.clone();
    for operation in &change.lowered.operations {
        let key = format!("{}/{}", change.mount, operation.document);
        if docs.documents.contains_key(&key) {
            continue;
        }
        let text = vibe_dialect::openspec::patch::new_capability_text(
            &source.tree,
            &change.id,
            &operation.document,
        );
        let file = format!("specs/{}/spec.md", operation.document);
        let Some(lexed) = vibe_dialect::openspec::lex::lex(text.as_bytes()) else {
            continue;
        };
        let (spec, _) = vibe_dialect::openspec::baseline::lower_capability_spec(
            &lexed,
            &file,
            &operation.document,
        );
        docs.documents.insert(
            key.clone(),
            CurrentDocument {
                document: key,
                path: node_path(&source.directory, &file),
                form: DocumentForm::Markdown,
                bytes: text.into_bytes(),
                doc: spec.doc,
            },
        );
    }
    docs
}

/// Every closed change of the row, and this change as the archive will hold
/// it once the fold moved it there (PROP-082 TOMBSTONES-FROM-ARCHIVE).
fn closed_changes(
    change: &DialectChange,
    source: &DialectSourceRead,
    archive: &str,
) -> Vec<LoweredChange> {
    let mut closed: Vec<LoweredChange> = source
        .lowered
        .changes
        .iter()
        .filter(|lowered| lowered.space == Space::Closed)
        .cloned()
        .collect();
    let mut archived = change.lowered.clone();
    archived.space = Space::Closed;
    archived.name = archive.to_string();
    closed.push(archived);
    closed
}

/// Remove the tombstones among the top-level sections and the direct children of `Requirements`.
fn strip_tombstones(doc: &mut SpecDoc) {
    for section in &mut doc.sections {
        if section.id.as_deref() == Some("Requirements") {
            section.sections.retain(|child| !is_tombstone(child));
        }
    }
    doc.sections.retain(|section| !is_tombstone(section));
}

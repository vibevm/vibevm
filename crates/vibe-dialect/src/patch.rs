//! Writing dialect files (PROP-081 §8): the patch interface an edition
//! implements, the one function that applies text edits, and the in-memory
//! half of the post-verify of a fold.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND");

use std::collections::{BTreeMap, BTreeSet};

use specmark::spec;
use vibe_core::manifest::change::OperationClass;
use vibe_specdoc::doc::{Section, SpecDoc};

use crate::diagnostic::{
    Diagnostic, INVALID_TEXT_EDIT, POST_VERIFY_MISMATCH, Severity, sort_diagnostics,
};
use crate::recipe::{Lowered, LoweredDocument, LoweringRecipe, SourceFile, SourceTree, Space};

/// The patch interface of an edition that supports writing: the text edits
/// that turn a source tree into one whose lowering holds the result of the
/// operations, or the diagnostics that say why it cannot. `plan` is pure.
///
/// ```
/// use vibe_dialect::{Diagnostic, PatchBackend, PlannedOperation, SourceTree, TextEdit};
/// struct Unchanged;
/// impl PatchBackend for Unchanged {
///     fn plan(
///         &self,
///         _input: &SourceTree,
///         _operations: &[PlannedOperation],
///     ) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
///         Ok(Vec::new())
///     }
/// }
/// assert_eq!(Unchanged.plan(&SourceTree::default(), &[]), Ok(Vec::new()));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND")]
pub trait PatchBackend {
    /// The text edits for `operations`, which the fold passes in fold order.
    fn plan(
        &self,
        input: &SourceTree,
        operations: &[PlannedOperation],
    ) -> Result<Vec<TextEdit>, Vec<Diagnostic>>;
}

/// One operation a fold will apply, as a patch backend receives it: a
/// target and a parent are named by document path and unit id, because a
/// backend knows neither the coordinate nor the mount.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PLANNED-OPERATION")]
pub struct PlannedOperation {
    /// The operation id of the change.
    pub id: String,
    /// Add, Replace, Retext, Remove, Rename or Move.
    pub class: OperationClass,
    /// Document path of the target, below the mount.
    pub document: String,
    /// Id of the target unit; for Add, the id of the new unit.
    pub target: String,
    /// Add and Move: id of the parent unit; `None` is the top level.
    pub parent: Option<String>,
    /// Rename: the new key.
    pub to_key: Option<String>,
    /// Remove: the reason.
    pub reason: Option<String>,
    /// Remove: a full `spec://` address.
    pub heir: Option<String>,
    /// Add, Replace, Retext: the unit as the fold planned it.
    pub payload: Option<Section>,
    /// Source file of the entry that produced the operation, relative to the declared directory.
    pub source: String,
    /// First line of that entry.
    pub start_line: u32,
    /// Last line of that entry.
    pub end_line: u32,
}

/// One text edit: the bytes `start..end` of the file `path`, relative to the
/// declared directory, become `replacement`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES")]
pub struct TextEdit {
    pub path: String,
    /// Byte offset of the first replaced byte.
    pub start: usize,
    /// Byte offset after the last replaced byte.
    pub end: usize,
    pub replacement: Vec<u8>,
}

/// The digest a fold planned for one unit it touches.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
pub struct PlannedDigest {
    /// Document path, below the mount.
    pub document: String,
    /// Unit id.
    pub id: String,
    /// The unit digest planned in step 6 of the fold.
    pub digest: String,
}

/// The in-memory half of the post-verify: the edited tree, its lowering and
/// every difference from the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
pub struct PatchVerification {
    pub edited: SourceTree,
    pub lowered: Lowered,
    /// One `post-verify-mismatch` per difference; empty when the edits hold the plan.
    pub mismatches: Vec<Diagnostic>,
}

/// Apply `edits` to `input`. Every rule is checked first; when one is broken
/// nothing is applied and each broken rule gives one `invalid-text-edit`
/// diagnostic. Offsets are those of the original file, as when the edits of
/// a file are applied from its end to its start. The new tree is sorted by path.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES")]
pub fn apply_edits(input: &SourceTree, edits: &[TextEdit]) -> Result<SourceTree, Vec<Diagnostic>> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for file in &input.files {
        files
            .entry(file.path.clone())
            .or_insert_with(|| file.bytes.clone());
    }
    let mut by_path: BTreeMap<&str, Vec<&TextEdit>> = BTreeMap::new();
    for edit in edits {
        by_path.entry(edit.path.as_str()).or_default().push(edit);
    }
    let mut broken = Vec::new();
    let mut edited = Vec::new();
    for (path, mut list) in by_path {
        list.sort_by_key(|edit| (edit.start, edit.end));
        let bytes = match files.get(path) {
            Some(original) => match edited_bytes(path, original, &list) {
                Ok(bytes) => bytes,
                Err(found) => {
                    broken.extend(found);
                    continue;
                }
            },
            None => match list.as_slice() {
                [only] if only.start == 0 && only.end == 0 => only.replacement.clone(),
                _ => {
                    broken.extend(list.iter().map(|edit| {
                        invalid(
                            path,
                            format!(
                                "the edit {}..{} creates `{path}`, so it must be the only edit of that path and span 0..0",
                                edit.start, edit.end
                            ),
                        )
                    }));
                    continue;
                }
            },
        };
        if std::str::from_utf8(&bytes).is_err() {
            broken.push(invalid(
                path,
                format!("`{path}` is not valid UTF-8 after the edits"),
            ));
            continue;
        }
        edited.push((path.to_string(), bytes));
    }
    if !broken.is_empty() {
        sort_diagnostics(&mut broken);
        return Err(broken);
    }
    files.extend(edited);
    Ok(SourceTree {
        files: files
            .into_iter()
            .map(|(path, bytes)| SourceFile { path, bytes })
            .collect(),
    })
}

/// The bytes of an existing file after its edits (sorted by start), or one
/// diagnostic per broken rule.
fn edited_bytes(
    path: &str,
    original: &[u8],
    list: &[&TextEdit],
) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let mut broken = Vec::new();
    for edit in list {
        if edit.start > edit.end || edit.end > original.len() {
            broken.push(invalid(
                path,
                format!(
                    "the edit {}..{} of `{path}` does not lie inside the file of {} bytes",
                    edit.start,
                    edit.end,
                    original.len()
                ),
            ));
        } else if !on_boundary(original, edit.start) || !on_boundary(original, edit.end) {
            broken.push(invalid(
                path,
                format!(
                    "the edit {}..{} of `{path}` does not start and end on UTF-8 character boundaries",
                    edit.start, edit.end
                ),
            ));
        }
    }
    for (first, second) in list.iter().zip(list.iter().skip(1)) {
        if second.start < first.end || second.start == first.start {
            broken.push(invalid(
                path,
                format!(
                    "the edits {}..{} and {}..{} of `{path}` overlap",
                    first.start, first.end, second.start, second.end
                ),
            ));
        }
    }
    if !broken.is_empty() {
        return Err(broken);
    }
    let mut bytes = Vec::with_capacity(original.len());
    let mut at = 0;
    for edit in list {
        bytes.extend_from_slice(original.get(at..edit.start).unwrap_or_default());
        bytes.extend_from_slice(&edit.replacement);
        at = edit.end;
    }
    bytes.extend_from_slice(original.get(at..).unwrap_or_default());
    Ok(bytes)
}

/// True when `offset` lies on a boundary of a UTF-8 character of `bytes`:
/// the end, or a byte that does not continue a character.
fn on_boundary(bytes: &[u8], offset: usize) -> bool {
    offset == bytes.len() || bytes.get(offset).is_some_and(|byte| byte & 0xC0 != 0x80)
}

fn invalid(path: &str, message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code: INVALID_TEXT_EDIT,
        message,
        file: Some(path.to_string()),
        start_line: None,
        end_line: None,
        address: None,
        fix: None,
    }
}

/// Apply `edits` in memory, lower the edited tree with `recipe` and compare
/// it with the plan: every planned unit has its planned digest; no removed
/// or renamed id is still a live unit; every unit of a target document that
/// no operation affects keeps its digest. `before` is the lowering of
/// `input`. The affected units are each target and every unit inside it,
/// the parent of each add and move, the parent a moved unit leaves, and
/// every section that contains one of these. `Err` holds the
/// `invalid-text-edit` diagnostics of `apply_edits`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
pub fn verify_patch(
    recipe: &dyn LoweringRecipe,
    input: &SourceTree,
    before: &Lowered,
    edits: &[TextEdit],
    operations: &[PlannedOperation],
    planned: &[PlannedDigest],
) -> Result<PatchVerification, Vec<Diagnostic>> {
    let edited = apply_edits(input, edits)?;
    let lowered = recipe.lower(&edited);
    let mut mismatches = Vec::new();
    for unit in planned {
        let found = baseline(&lowered, &unit.document)
            .and_then(|document| find(&document.doc.sections, &unit.id));
        if found.is_none_or(|section| vibe_specdoc::unit_digest(section) != unit.digest) {
            mismatches.push(mismatch(
                file_of(&lowered, before, &unit.document),
                format!(
                    "the unit `{}` of `{}` does not have the planned digest after the edits",
                    unit.id, unit.document
                ),
            ));
        }
    }
    for operation in operations {
        if !matches!(
            operation.class,
            OperationClass::Remove | OperationClass::Rename
        ) {
            continue;
        }
        let live = baseline(&lowered, &operation.document)
            .and_then(|document| find(&document.doc.sections, &operation.target))
            .is_some_and(|section| !is_tombstone(section));
        if live {
            mismatches.push(mismatch(
                file_of(&lowered, before, &operation.document),
                format!(
                    "the unit `{}` of `{}` is still live after the edits",
                    operation.target, operation.document
                ),
            ));
        }
    }
    let documents: BTreeSet<&str> = operations
        .iter()
        .map(|operation| operation.document.as_str())
        .collect();
    for name in documents {
        let Some(old) = baseline(before, name) else {
            continue;
        };
        let touched = affected(
            &old.doc,
            operations
                .iter()
                .filter(|operation| operation.document == name),
        );
        let new = baseline(&lowered, name);
        for (section, _) in units(&old.doc) {
            let Some(id) = section.id.as_deref() else {
                continue;
            };
            if touched.contains(id) {
                continue;
            }
            let kept = new
                .and_then(|document| find(&document.doc.sections, id))
                .is_some_and(|now| {
                    vibe_specdoc::unit_digest(now) == vibe_specdoc::unit_digest(section)
                });
            if !kept {
                mismatches.push(mismatch(
                    file_of(&lowered, before, name),
                    format!("the unit `{id}` of `{name}` changed although no operation touches it"),
                ));
            }
        }
    }
    sort_diagnostics(&mut mismatches);
    Ok(PatchVerification {
        edited,
        lowered,
        mismatches,
    })
}

fn mismatch(file: Option<String>, message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code: POST_VERIFY_MISMATCH,
        message,
        file,
        start_line: None,
        end_line: None,
        address: None,
        fix: None,
    }
}

fn baseline<'a>(lowered: &'a Lowered, path: &str) -> Option<&'a LoweredDocument> {
    lowered
        .documents
        .iter()
        .find(|document| document.space == Space::Baseline && document.path == path)
}

/// The source file of a document, from the edited lowering or else from the one before.
fn file_of(lowered: &Lowered, before: &Lowered, path: &str) -> Option<String> {
    baseline(lowered, path)
        .or_else(|| baseline(before, path))
        .map(|document| document.source.clone())
}

fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|section| {
        if section.id.as_deref() == Some(id) {
            Some(section)
        } else {
            find(&section.sections, id)
        }
    })
}

fn is_tombstone(section: &Section) -> bool {
    section
        .status
        .as_ref()
        .is_some_and(|status| status.state.as_str() == "void")
}

/// Every section with an id, in document order, with the ids of the
/// sections that contain it, outermost first.
fn units(doc: &SpecDoc) -> Vec<(&Section, Vec<String>)> {
    fn walk<'a>(
        sections: &'a [Section],
        ancestors: &mut Vec<String>,
        out: &mut Vec<(&'a Section, Vec<String>)>,
    ) {
        for section in sections {
            match &section.id {
                Some(id) => {
                    out.push((section, ancestors.clone()));
                    ancestors.push(id.clone());
                    walk(&section.sections, ancestors, out);
                    ancestors.pop();
                }
                None => walk(&section.sections, ancestors, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(&doc.sections, &mut Vec::new(), &mut out);
    out
}

/// The ids of the units of `doc` that `operations` affect.
fn affected<'a>(
    doc: &SpecDoc,
    operations: impl Iterator<Item = &'a PlannedOperation>,
) -> BTreeSet<String> {
    let all = units(doc);
    let mut targets = BTreeSet::new();
    let mut anchors = BTreeSet::new();
    for operation in operations {
        targets.insert(operation.target.clone());
        anchors.insert(operation.target.clone());
        if matches!(operation.class, OperationClass::Add | OperationClass::Move) {
            anchors.extend(operation.parent.clone());
        }
        if operation.class == OperationClass::Move {
            let left = all
                .iter()
                .find(|(section, _)| section.id.as_deref() == Some(operation.target.as_str()))
                .and_then(|(_, ancestors)| ancestors.last().cloned());
            anchors.extend(left);
        }
    }
    let mut affected = anchors.clone();
    for (section, ancestors) in &all {
        let Some(id) = section.id.as_deref() else {
            continue;
        };
        if ancestors.iter().any(|ancestor| targets.contains(ancestor)) {
            affected.insert(id.to_string());
        }
        if anchors.contains(id) {
            affected.extend(ancestors.iter().cloned());
        }
    }
    affected
}

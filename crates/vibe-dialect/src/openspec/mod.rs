//! The edition `openspec/2.2` of the dialect `openspec` (PROP-082): the
//! files of an OpenSpec directory read into lowered documents, lowered
//! changes and diagnostics. The module owns its lexer; no other edition
//! uses it (PROP-081 EDITION-ADDRESS-IMMUTABILITY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#EDITION-IDENTITY");

pub mod archive;
pub mod baseline;
pub mod change;
mod enrichment;
pub mod lex;
pub mod rules;

pub mod patch;

use std::collections::{BTreeMap, btree_map::Entry};

use crate::diagnostic::{Diagnostic, Severity, UNSUPPORTED_CONSTRUCT, sort_diagnostics};
use crate::recipe::{
    AreaPath, Lowered, LoweredDocument, LoweringRecipe, RecipeId, SourceTree, Space,
};

pub const RECIPE_ID: RecipeId = RecipeId {
    dialect: "openspec",
    edition: "2.2",
    revision: 1,
};
pub const AREA: &[AreaPath] = &[AreaPath::All];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#EDITION-IDENTITY")]
pub struct OpenSpec22;

impl LoweringRecipe for OpenSpec22 {
    fn id(&self) -> RecipeId {
        RECIPE_ID
    }
    fn lower(&self, input: &SourceTree) -> Lowered {
        lower(input)
    }
}

/// Lower capabilities from the supplied bytes only; callers need not pre-sort the tree.
pub fn lower(input: &SourceTree) -> Lowered {
    let mut files: Vec<_> = input.files.iter().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.bytes.cmp(&b.bytes)));
    let mut lowered = Lowered::default();
    let mut baseline = baseline::lower_baseline(&files, &mut lowered.diagnostics);
    for document in &baseline {
        lowered
            .diagnostics
            .extend(rules::capability_rules(&document.source, &document.spec));
    }
    let keys = baseline
        .iter()
        .map(|b| {
            (
                b.capability.clone(),
                b.spec.requirements.iter().map(|r| r.key.clone()).collect(),
            )
        })
        .collect();
    let config_schema = change::read_config(&files, &mut lowered.diagnostics);
    for open in change::open_changes(&files, &mut lowered.diagnostics) {
        let (change, documents) = change::lower_open_change(
            &open,
            &files,
            &keys,
            config_schema.as_ref(),
            &mut lowered.diagnostics,
        );
        lowered.changes.push(change);
        lowered.documents.extend(documents);
    }
    for archived in archive::archived_changes(&files, &mut lowered.diagnostics) {
        let (history, documents) =
            archive::lower_archived_change(&archived, &files, &mut lowered.diagnostics);
        lowered.changes.push(history);
        lowered.documents.extend(documents);
    }
    for document in &mut baseline {
        let fates = archive::fates(&document.capability, &lowered.changes);
        archive::add_tombstones_checked(
            &mut document.spec.doc,
            &fates,
            &document.source,
            &document.spec.fact_origins,
            &mut lowered.diagnostics,
        );
    }
    lowered
        .documents
        .extend(baseline.into_iter().map(|b| LoweredDocument {
            fact_origins: b.spec.fact_origins,
            path: b.capability,
            space: Space::Baseline,
            change: None,
            source: b.source,
            doc: b.spec.doc,
            units: b.spec.units,
        }));
    finish(&mut lowered);
    lowered
}

/// Resolve collisions by source path before ordering the surviving output by document path.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DOCUMENT-PATH-COLLISION"
)]
pub fn finish(lowered: &mut Lowered) {
    lowered.documents.sort_by(|a, b| a.source.cmp(&b.source));
    let mut sources = BTreeMap::new();
    lowered.documents.retain(|doc| match sources.entry(doc.path.to_ascii_lowercase()) {
        Entry::Vacant(slot) => { slot.insert(doc.source.clone()); true }
        Entry::Occupied(slot) => {
            let severity = if doc.space == Space::Closed { Severity::Info } else { Severity::Error };
            lowered.diagnostics.push(diagnostic(severity, UNSUPPORTED_CONSTRUCT,format!("the document path `{}` collides with the document of `{}` when letter case is ignored, so this file gives no document", doc.path,slot.get()), &doc.source,None));
            false
        }
    });
    lowered.documents.sort_by(|a, b| a.path.cmp(&b.path));
    lowered
        .changes
        .sort_by(|a, b| a.directory.cmp(&b.directory));
    sort_diagnostics(&mut lowered.diagnostics);
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-079#LOWERED-DOCUMENT-PATH-REFUSED-SEGMENTS"
)]
pub fn is_document_path(path: &str) -> bool {
    let mut segments = path.split('/').peekable();
    while let Some(segment) = segments.next() {
        let mut bytes = segment.bytes();
        if !bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
            || !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return false;
        }
        if segments.peek().is_none()
            && let Some(suffix) = segment
                .strip_prefix("PROP-")
                .or_else(|| segment.strip_prefix("FEAT-"))
            && let Some((number, _)) = suffix.split_once('-')
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
        {
            return false;
        }
    }
    true
}

/// One diagnostic of this edition (PROP-081 DIAGNOSTIC-FIELDS): the source
/// file as the source tree names it, its lines when there are any, no
/// address (a recipe does not know the coordinate) and no fix.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE")]
pub fn diagnostic(
    severity: Severity,
    code: &'static str,
    message: String,
    file: &str,
    lines: Option<(u32, u32)>,
) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message,
        file: Some(file.to_string()),
        start_line: lines.map(|(start, _)| start),
        end_line: lines.map(|(_, end)| end),
        address: None,
        fix: None,
    }
}

#[cfg(test)]
mod lex_tests;

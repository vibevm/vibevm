//! The edition `speckit/1.4` of the dialect `speckit` (PROP-083): the files
//! of a Spec Kit project read as lowered documents, lowered changes and
//! diagnostics. The edition owns its lexer; no other edition uses it
//! (PROP-081 #EDITION-ADDRESS-IMMUTABILITY).
//!
//! The declared directory holds `specs/` and `.specify/`. Every directory
//! `specs/<feature>/` is one feature and one change; the constitution is in
//! force. A path outside this area is no file of the dialect: it changes
//! nothing and gets no diagnostic.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY");

pub mod body;
pub mod constitution;
mod enrichment;
pub mod lex;
pub mod other;
pub mod questions;
pub mod rules;
pub mod spec;
pub mod tasks;

#[cfg(test)]
mod lex_tests;

use std::collections::BTreeMap;

use specmark::spec;

use crate::diagnostic::{Diagnostic, sort_diagnostics};
use crate::recipe::{
    AreaPath, Lowered, LoweredChange, LoweredDocument, LoweringRecipe, RecipeId, SourceFile,
    SourceTree, Space, in_area,
};

/// The constitution, relative to the declared directory.
pub const CONSTITUTION: &str = ".specify/memory/constitution.md";

/// The area of the edition (PROP-081 #EDITION-AREA, PROP-083 #DECLARED-DIRECTORY-LAYOUT).
pub const AREA: &[AreaPath] = &[AreaPath::Under("specs"), AreaPath::File(CONSTITUTION)];

/// The recipe of the edition `speckit/1.4`, revision 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY")]
pub struct SpecKit14;

impl LoweringRecipe for SpecKit14 {
    fn id(&self) -> RecipeId {
        RecipeId {
            dialect: "speckit",
            edition: "1.4",
            revision: 1,
        }
    }

    fn lower(&self, input: &SourceTree) -> Lowered {
        lower(input)
    }
}

/// Where a path of the area lies (#DECLARED-DIRECTORY-LAYOUT).
enum Place<'a> {
    /// Directly in `specs/`.
    Stray,
    /// Below `specs/<name>/`.
    Feature(&'a str),
    /// The constitution.
    Constitution,
}

fn place(path: &str) -> Place<'_> {
    match path
        .strip_prefix("specs/")
        .and_then(|below| below.split_once('/'))
    {
        Some((name, _)) => Place::Feature(name),
        None if path == CONSTITUTION => Place::Constitution,
        None => Place::Stray,
    }
}

/// What the edition makes of an admitted file (#FEATURE-FILES).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// `specs/<feature>/spec.md`.
    Spec,
    /// `specs/<feature>/tasks.md`.
    Tasks,
    /// Every other Markdown file below a feature directory.
    Plain,
    /// `.specify/memory/constitution.md`.
    Constitution,
}

/// A file that passed every file rule.
struct Admitted<'a> {
    source: &'a str,
    /// The document path.
    path: String,
    /// The feature; `None` for the constitution.
    feature: Option<&'a str>,
    role: Role,
    text: &'a str,
}

/// Lower one source tree (PROP-083 sections 2 to 10).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#FEATURE-DISCOVERY")]
fn lower(input: &SourceTree) -> Lowered {
    let mut files: Vec<&SourceFile> = input
        .files
        .iter()
        .filter(|file| in_area(AREA, &file.path))
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.bytes.cmp(&b.bytes)));
    files.dedup_by(|later, earlier| later.path == earlier.path);
    let mut changes: BTreeMap<String, LoweredChange> = BTreeMap::new();
    let mut admitted: Vec<Admitted<'_>> = Vec::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    for file in files {
        let feature = match place(&file.path) {
            Place::Stray => {
                diagnostics.push(rules::stray_file(&file.path));
                continue;
            }
            Place::Feature(name) if !is_feature_name(name) => {
                diagnostics.push(rules::feature_name_refused(&file.path, name));
                continue;
            }
            Place::Feature(name) => {
                changes
                    .entry(name.to_string())
                    .or_insert_with(|| feature_change(name));
                Some(name)
            }
            Place::Constitution => None,
        };
        if let Some(found) = admit(file, feature, &mut diagnostics) {
            admitted.push(found);
        }
    }
    let admitted = settle_collisions(admitted, &mut diagnostics);
    let mut documents: Vec<LoweredDocument> = Vec::new();
    for file in &admitted {
        let feature = file.feature.unwrap_or_default();
        match file.role {
            Role::Spec => {
                let lowered = spec::lower_spec(feature, file.source, &file.path, file.text);
                documents.push(lowered.document);
                diagnostics.extend(lowered.diagnostics);
                if let Some(change) = changes.get_mut(feature) {
                    change.questions = lowered.questions;
                }
            }
            Role::Tasks | Role::Plain => {
                let (document, found) =
                    other::lower_plain(feature, file.source, &file.path, file.text);
                documents.push(document);
                diagnostics.extend(found);
            }
            Role::Constitution => {
                let (document, found) = constitution::lower_constitution(file.source, file.text);
                documents.push(document);
                diagnostics.extend(found);
            }
        }
    }
    for file in admitted.iter().filter(|file| file.role == Role::Tasks) {
        let feature = file.feature.unwrap_or_default();
        let units = unit_ids(&documents, feature);
        let (items, found) = tasks::work_items(feature, file.source, file.text, &units);
        diagnostics.extend(found);
        if let Some(change) = changes.get_mut(feature) {
            change.work_items = items;
        }
    }
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    sort_diagnostics(&mut diagnostics);
    Lowered {
        documents,
        changes: changes.into_values().collect(),
        diagnostics,
    }
}

/// The file rules for one file of the area: Markdown only
/// (#RULE-NON-MARKDOWN-FILE), UTF-8 only (#RULE-NOT-UTF8), a document path
/// PROP-079 admits (#FEATURE-DOCUMENT-PATHS); and its role (#FEATURE-FILES).
fn admit<'a>(
    file: &'a SourceFile,
    feature: Option<&'a str>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Admitted<'a>> {
    if !file.path.ends_with(".md") {
        diagnostics.push(rules::non_markdown_file(&file.path));
        return None;
    }
    let Ok(text) = std::str::from_utf8(&file.bytes) else {
        diagnostics.push(rules::not_utf8(&file.path));
        return None;
    };
    let (path, role) = match feature {
        Some(name) => {
            let below = file.path.strip_prefix("specs/").unwrap_or_default();
            let rest = below
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('/'))
                .unwrap_or_default();
            let role = match rest {
                "spec.md" => Role::Spec,
                "tasks.md" => Role::Tasks,
                _ => Role::Plain,
            };
            (below.strip_suffix(".md").unwrap_or(below).to_string(), role)
        }
        None => ("constitution".to_string(), Role::Constitution),
    };
    if !is_document_path(&path) {
        diagnostics.push(rules::document_path_refused(&file.path, &path));
        return None;
    }
    Some(Admitted {
        source: &file.path,
        path,
        feature,
        role,
        text,
    })
}

/// PROP-081 #LOWERED-DOCUMENT: of the admitted files whose document paths are
/// equal when ASCII letters are compared without regard to case, the first in
/// byte order of its source path keeps its document; each other one is
/// reported and dropped. `admitted` is in byte order of the source paths.
fn settle_collisions<'a>(
    admitted: Vec<Admitted<'a>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Admitted<'a>> {
    let mut kept: Vec<Admitted<'a>> = Vec::new();
    for file in admitted {
        if let Some(first) = kept
            .iter()
            .find(|earlier| earlier.path.eq_ignore_ascii_case(&file.path))
        {
            diagnostics.push(rules::path_collision(
                file.source,
                &file.path,
                first.source,
                &first.path,
            ));
            continue;
        }
        kept.push(file);
    }
    kept
}

/// #FEATURE-NAME: `^[0-9A-Za-z][0-9A-Za-z_-]*$`.
fn is_feature_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// PROP-079 #LOWERED-DOCUMENT-PATH and #LOWERED-DOCUMENT-PATH-REFUSED-SEGMENTS.
fn is_document_path(path: &str) -> bool {
    let segment_ok = |segment: &str| {
        let mut chars = segment.chars();
        chars
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    let last = path.rsplit('/').next().unwrap_or(path);
    path.split('/').all(segment_ok) && !routed_name(last)
}

/// A last segment the address router shortens: `PROP-` or `FEAT-`, one or
/// more ASCII digits, then `-`.
fn routed_name(segment: &str) -> bool {
    ["PROP-", "FEAT-"].iter().any(|prefix| {
        segment.strip_prefix(prefix).is_some_and(|rest| {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            digits > 0
                && rest
                    .get(digits..)
                    .is_some_and(|after| after.starts_with('-'))
        })
    })
}

/// The change of a feature (#FEATURE-IS-A-CHANGE-SPACE): named after the
/// feature, in space `change`, with no operation, question, work item or
/// role file yet.
fn feature_change(name: &str) -> LoweredChange {
    LoweredChange {
        name: name.to_string(),
        space: Space::Change,
        directory: format!("specs/{name}"),
        operations: Vec::new(),
        questions: Vec::new(),
        work_items: Vec::new(),
        roles: Vec::new(),
    }
}

/// The unit ids of the lowered document `<feature>/spec`, empty when it was
/// not lowered (#TASK-STORY-LABEL).
fn unit_ids(documents: &[LoweredDocument], feature: &str) -> Vec<String> {
    let path = format!("{feature}/spec");
    documents
        .iter()
        .filter(|document| document.path == path)
        .flat_map(|document| document.units.iter().map(|unit| unit.id.clone()))
        .collect()
}

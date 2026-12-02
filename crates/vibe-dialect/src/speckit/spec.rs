//! The feature specification `spec.md` (PROP-083 section 4): the document
//! `<feature>/spec` in space `change`, with its title, its preamble, the
//! sections of its `##` and `###` headings and its units.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH");

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use specmark::spec;
use vibe_specdoc::doc::{SpecDoc, Title};
use vibe_specdoc::names::encode_title;

use super::body::{Assembled, BodyPlan, UnitHead, assemble};
use super::lex::{Heading, Lexed, Line, Outline, is_match, lex, pattern};
use super::rules::{self, Keys};
use crate::diagnostic::Diagnostic;
use crate::recipe::{LoweredDocument, Space};

static EDGE_CASES: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^### Edge Cases( \*\([^)]*\)\*)?$"));
static KEY_ENTITIES: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^### Key Entities( \*\([^)]*\)\*)?$"));
static ASSUMPTIONS: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^## Assumptions( \*\([^)]*\)\*)?$"));

/// What lowering one `spec.md` gives.
#[derive(Debug)]
pub struct SpecLowering {
    pub document: LoweredDocument,
    pub diagnostics: Vec<Diagnostic>,
}

/// Lower `specs/<feature>/spec.md` (#SPEC-DOCUMENT-PATH): `source` is its
/// path in the source tree and `path` its document path `<feature>/spec`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH")]
pub fn lower_spec(feature: &str, source: &str, path: &str, text: &str) -> SpecLowering {
    let lexed = lex(source, text, Outline::Spec);
    let mut diagnostics = lexed.diagnostics.clone();
    let mut keys = Keys::default();
    let heads = heads(source, &lexed, &mut keys, &mut diagnostics);
    let plans = vec![BodyPlan::default(); lexed.headings.len() + 1];
    let Assembled {
        preamble,
        sections,
        units,
        diagnostics: found,
    } = assemble(source, &lexed, &heads, &plans);
    diagnostics.extend(found);
    let doc = SpecDoc {
        title: Some(Title {
            text: title(&lexed, feature),
            id: None,
        }),
        preamble,
        sections,
        ..SpecDoc::default()
    };
    SpecLowering {
        document: LoweredDocument {
            path: path.to_string(),
            space: Space::Change,
            change: Some(feature.to_string()),
            source: source.to_string(),
            doc,
            units,
        },
        diagnostics,
    }
}

/// #SPEC-TITLE: the title text without `Feature Specification: `, trimmed,
/// or the feature name when the file has no title line.
fn title(lexed: &Lexed, feature: &str) -> String {
    let text = lexed
        .title
        .and_then(|index| lexed.lines.get(index))
        .and_then(|line| line.text.strip_prefix("# "));
    match text {
        Some(text) => text
            .strip_prefix("Feature Specification: ")
            .unwrap_or(text)
            .trim()
            .to_string(),
        None => feature.to_string(),
    }
}

/// The unit each heading opens, if any.
fn heads(
    source: &str,
    lexed: &Lexed,
    keys: &mut Keys,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Option<UnitHead>> {
    let mut heads = Vec::with_capacity(lexed.headings.len());
    for heading in &lexed.headings {
        let head = lexed
            .lines
            .get(heading.line)
            .and_then(|line| plain_unit(source, line, heading, keys, diagnostics));
        heads.push(head);
    }
    heads
}

/// #KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS: a plain unit with a key, an id by
/// the `title` policy and a label, but no kind.
fn plain_unit(
    source: &str,
    line: &Line,
    heading: &Heading,
    keys: &mut Keys,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<UnitHead> {
    let (key, label) = if is_match(&EDGE_CASES, &line.text) {
        ("Edge Cases", "speckit:edge-cases")
    } else if is_match(&KEY_ENTITIES, &line.text) {
        ("Key Entities", "speckit:key-entities")
    } else if is_match(&ASSUMPTIONS, &line.text) {
        ("Assumptions", "speckit:assumptions")
    } else {
        return None;
    };
    let id = encode_title(key).ok()?;
    if let Err(first) = keys.claim(key, line.number) {
        diagnostics.push(rules::duplicate_key(source, key, line.number, first));
        return None;
    }
    Some(UnitHead {
        id,
        key: key.to_string(),
        kind: None,
        label: Some(label.to_string()),
        title: heading.text.clone(),
        attrs: BTreeMap::new(),
    })
}

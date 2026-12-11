//! The constitution `.specify/memory/constitution.md` (PROP-083 section 8):
//! the baseline document `constitution`, whose `###` headings inside
//! `## Core Principles` are the units of kind `principle`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#CONSTITUTION-DOCUMENT");

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use specmark::spec;
use vibe_specdoc::UnitKind;
use vibe_specdoc::doc::{SpecDoc, Title};
use vibe_specdoc::names::encode_title;

use super::body::{Assembled, BodyPlan, UnitHead, assemble};
use super::lex::{Lexed, Outline, captures, group, lex, pattern};
use super::rules::{self, Keys};
use crate::diagnostic::Diagnostic;
use crate::recipe::{LoweredDocument, Space};

static NUMERAL: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^[IVXLCDM]+\. (.+)$"));

/// The heading line of the principles section (#PRINCIPLE-HEADER).
const CORE_PRINCIPLES: &str = "## Core Principles";

/// Lower the constitution (#CONSTITUTION-DOCUMENT); `source` is its path in
/// the source tree.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#CONSTITUTION-DOCUMENT")]
pub fn lower_constitution(source: &str, text: &str) -> (LoweredDocument, Vec<Diagnostic>) {
    let lexed = lex(source, text, Outline::Spec);
    let mut diagnostics = lexed.diagnostics.clone();
    let mut keys = Keys::default();
    let heads: Vec<Option<UnitHead>> = (0..lexed.headings.len())
        .map(|index| principle(source, &lexed, index, &mut keys, &mut diagnostics))
        .collect();
    let plans = vec![BodyPlan::default(); lexed.headings.len() + 1];
    let Assembled {
        preamble,
        sections,
        units,
        diagnostics: found,
    } = assemble(source, &lexed, &heads, &plans);
    diagnostics.extend(found);
    let title = lexed
        .title
        .and_then(|index| lexed.lines.get(index))
        .and_then(|line| line.text.strip_prefix("# "))
        .map_or_else(
            || "Constitution".to_string(),
            |text| text.trim().to_string(),
        );
    let doc = SpecDoc {
        title: Some(Title {
            text: title,
            id: None,
        }),
        preamble,
        sections,
        ..SpecDoc::default()
    };
    let document = LoweredDocument {
        fact_origins: Vec::new(),
        path: "constitution".to_string(),
        space: Space::Baseline,
        change: None,
        source: source.to_string(),
        doc,
        units,
    };
    (document, diagnostics)
}

/// #PRINCIPLE-HEADER: a level-3 heading inside `## Core Principles` opens a
/// principle unless its key gives no id (#RULE-MALFORMED-ID) or repeats an
/// earlier key (#RULE-DUPLICATE-ID).
fn principle(
    source: &str,
    lexed: &Lexed,
    index: usize,
    keys: &mut Keys,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<UnitHead> {
    let heading = lexed.headings.get(index)?;
    let parent = heading
        .parent
        .and_then(|parent| lexed.headings.get(parent))?;
    let parent_text = lexed
        .lines
        .get(parent.line)
        .map_or("", |line| line.text.as_str());
    if heading.level != 3 || parent_text != CORE_PRINCIPLES {
        return None;
    }
    let number = lexed.lines.get(heading.line)?.number;
    let key = match captures(&NUMERAL, &heading.text) {
        Some(found) => group(&found, 1).to_string(),
        None => heading.text.clone(),
    };
    let id = match encode_title(&key) {
        Ok(id) => id,
        Err(error) => {
            diagnostics.push(rules::invalid_key(
                source,
                &key,
                number,
                "principle name",
                &format!("{error:?}"),
            ));
            return None;
        }
    };
    if let Err(first) = keys.claim(&key, number) {
        diagnostics.push(rules::duplicate_key(source, &key, number, first));
        return None;
    }
    Some(UnitHead {
        id,
        key,
        kind: Some(UnitKind::Principle),
        label: None,
        title: heading.text.clone(),
        attrs: BTreeMap::new(),
    })
}

//! The feature specification `spec.md` (PROP-083 section 4): the document
//! `<feature>/spec` in space `change`, with its title, its preamble, the
//! sections of its `##` and `###` headings and its units.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH");

use specmark::spec;
use vibe_specdoc::doc::{SpecDoc, Title};

use super::body::{Assembled, BodyPlan, UnitHead, assemble};
use super::lex::{Lexed, Outline, lex};
use crate::diagnostic::Diagnostic;
use crate::recipe::{LoweredDocument, Space};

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
    let heads: Vec<Option<UnitHead>> = vec![None; lexed.headings.len()];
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

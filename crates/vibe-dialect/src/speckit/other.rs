//! Plan and the other documents of a feature (PROP-083 section 7): every
//! Markdown file of a feature but `spec.md`, `tasks.md` included, becomes a
//! plain lowered document; only explicit heading anchors introduce units.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#PLAN-AND-OTHER-DOCUMENTS");

use specmark::spec;
use vibe_specdoc::doc::Title;

use super::body::{BodyPlan, UnitHead, assemble};
use super::lex::{Outline, lex};
use crate::diagnostic::Diagnostic;
use crate::recipe::LoweredDocument;

/// Lower a plain document of the feature `feature` (#PLAIN-DOCUMENT-FORM):
/// `source` is its path in the source tree and `path` its document path.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#PLAIN-DOCUMENT-FORM")]
pub fn lower_plain(
    feature: &str,
    source: &str,
    path: &str,
    text: &str,
) -> (LoweredDocument, Vec<Diagnostic>) {
    let lexed = lex(source, text, Outline::Plain);
    let mut diagnostics = lexed.diagnostics.clone();
    let heads: Vec<Option<UnitHead>> = vec![None; lexed.headings.len()];
    let plans = vec![BodyPlan::default(); lexed.headings.len() + 1];
    let assembled = assemble(source, &lexed, &heads, &plans);
    let title = lexed
        .title
        .and_then(|index| lexed.lines.get(index))
        .and_then(|line| line.text.strip_prefix("# "))
        .map_or_else(
            || path.rsplit('/').next().unwrap_or(path).to_string(),
            |text| text.trim().to_string(),
        );
    let document = assembled.finish(
        Title {
            text: title,
            id: None,
        },
        path,
        source,
        Some(feature),
        &lexed,
        &mut diagnostics,
    );
    (document, diagnostics)
}

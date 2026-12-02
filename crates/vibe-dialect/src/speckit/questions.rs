//! The questions of a feature (PROP-083 section 5): every clarification
//! marker of `spec.md` is an open question, every clarification line under
//! `## Clarifications` an answered one.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#QUESTIONS-OF-THE-FEATURE");

use std::sync::LazyLock;

use regex::Regex;
use specmark::spec;

use super::lex::{Heading, Lexed, captures, group, pattern};
use super::rules;
use crate::diagnostic::Diagnostic;
use crate::recipe::{LoweredQuestion, QuestionState, UnitOrigin, UnitRef};

static MARKER: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"\[NEEDS CLARIFICATION: ([^\]]+)\]"));
static SESSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^### Session ([0-9]{4}-[0-9]{2}-[0-9]{2})$"));
static CLARIFICATION: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- Q: (.+?) \x{2192} A: (.+)$"));

/// The heading line of the clarifications section (#CLARIFICATIONS-SECTION).
const CLARIFICATIONS: &str = "## Clarifications";

/// The questions of the `spec.md` lowered to the document `document`, in
/// source order (#QUESTIONS-OF-THE-FEATURE); `units` are its unit origins.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#QUESTIONS-OF-THE-FEATURE")]
pub fn questions(
    document: &str,
    source: &str,
    lexed: &Lexed,
    units: &[UnitOrigin],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<LoweredQuestion> {
    let markers: &Option<Regex> = &MARKER;
    let mut found: Vec<LoweredQuestion> = Vec::new();
    for (index, line) in lexed.lines.iter().enumerate() {
        if line.masked {
            continue;
        }
        if let Some(session) = clarification_session(lexed, index)
            && line.text.starts_with("- Q: ")
        {
            match captures(&CLARIFICATION, &line.text) {
                Some(parts) => found.push(LoweredQuestion {
                    id: String::new(),
                    text: group(&parts, 1).to_string(),
                    state: QuestionState::Answered,
                    answer: Some(group(&parts, 2).to_string()),
                    session,
                    about: UnitRef {
                        document: document.to_string(),
                        id: None,
                    },
                    source: source.to_string(),
                    line: line.number,
                }),
                None => diagnostics.push(rules::clarification_near_miss(source, line.number)),
            }
        }
        let mut complete = 0usize;
        if let Some(marker) = markers {
            for parts in marker.captures_iter(&line.text) {
                let text = group(&parts, 1).trim();
                if text.is_empty() {
                    continue;
                }
                complete += 1;
                found.push(LoweredQuestion {
                    id: String::new(),
                    text: text.to_string(),
                    state: QuestionState::Open,
                    answer: None,
                    session: None,
                    about: UnitRef {
                        document: document.to_string(),
                        id: innermost_unit(units, line.number),
                    },
                    source: source.to_string(),
                    line: line.number,
                });
            }
        }
        if line.text.matches("[NEEDS CLARIFICATION").count() > complete {
            diagnostics.push(rules::incomplete_marker(source, line.number));
        }
    }
    for (position, question) in found.iter_mut().enumerate() {
        question.id = format!("q-{}", position + 1);
    }
    found
}

/// `Some` when line `index` lies in the body of the clarifications section
/// or of a level-3 section inside it; the inner value is the session date.
fn clarification_session(lexed: &Lexed, index: usize) -> Option<Option<String>> {
    let owner = lexed
        .headings
        .iter()
        .rev()
        .find(|heading| heading.line < index)?;
    if heading_text(lexed, owner) == CLARIFICATIONS {
        return Some(None);
    }
    let parent = owner.parent.and_then(|parent| lexed.headings.get(parent))?;
    if owner.level == 3 && heading_text(lexed, parent) == CLARIFICATIONS {
        let date = captures(&SESSION, heading_text(lexed, owner))
            .map(|parts| group(&parts, 1).to_string());
        return Some(date);
    }
    None
}

/// The text of the heading line of `heading`.
fn heading_text<'l>(lexed: &'l Lexed, heading: &Heading) -> &'l str {
    lexed
        .lines
        .get(heading.line)
        .map_or("", |line| line.text.as_str())
}

/// The id of the innermost unit whose line range holds `line`.
fn innermost_unit(units: &[UnitOrigin], line: u32) -> Option<String> {
    units
        .iter()
        .rev()
        .find(|unit| unit.start_line <= line && line <= unit.end_line)
        .map(|unit| unit.id.clone())
}

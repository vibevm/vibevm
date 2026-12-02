//! The rules of the edition openspec/2.2 that its grammar cannot express (PROP-082 section 8).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE");

use super::baseline::{CapabilitySpec, requirement::RequirementFacts};
use super::diagnostic;
use crate::diagnostic::{
    Diagnostic, NO_MODAL_WORD, NO_SCENARIO, SHORT_PURPOSE, Severity, UNSUPPORTED_CONSTRUCT,
};

/// Test whole ASCII words; a Unicode letter next to a modal is still a boundary in this edition.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NO-MODAL-WORD")]
pub fn has_modal_word(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|word| matches!(word, "SHALL" | "MUST"))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-EMPTY-BODY")]
pub fn requirement_rules(file: &str, facts: &RequirementFacts) -> Vec<Diagnostic> {
    let mut notes = Vec::new();
    let lines = Some((facts.start_line, facts.end_line));
    let key = &facts.key;
    if facts.text.is_empty() {
        notes.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            format!("requirement `{key}` has no text; state it in a sentence with SHALL or MUST"),
            file,
            lines,
        ));
    } else if !has_modal_word(&facts.text) {
        notes.push(diagnostic(
            Severity::Warning,
            NO_MODAL_WORD,
            format!("requirement `{key}` should contain SHALL or MUST"),
            file,
            lines,
        ));
    }
    if facts.scenarios == 0 {
        notes.push(diagnostic(
            Severity::Error,
            NO_SCENARIO,
            format!(
                "requirement `{key}` has no scenario; add a `####` heading with a body below it"
            ),
            file,
            lines,
        ));
    }
    notes
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-MISSING-SECTIONS"
)]
pub fn capability_rules(file: &str, spec: &CapabilitySpec) -> Vec<Diagnostic> {
    let mut notes = Vec::new();
    match &spec.purpose {
        None => notes.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            "this capability spec has no `## Purpose` section".into(),
            file,
            None,
        )),
        Some(purpose) if purpose.text.is_empty() => notes.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            "the Purpose section of this capability spec is empty".into(),
            file,
            Some((purpose.start_line, purpose.start_line)),
        )),
        Some(purpose) => {
            let count = purpose.text.chars().count();
            if count < 50 {
                notes.push(diagnostic(
                    Severity::Warning,
                    SHORT_PURPOSE,
                    format!(
                        "the Purpose has {count} characters; describe the capability in at least 50"
                    ),
                    file,
                    Some((purpose.start_line, purpose.end_line)),
                ));
            }
        }
    }
    match spec.requirements_lines {
        None => notes.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            "this capability spec has no `## Requirements` section".into(),
            file,
            None,
        )),
        Some((start, _)) if spec.requirements.is_empty() => notes.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            "the Requirements section of this capability spec holds no requirement".into(),
            file,
            Some((start, start)),
        )),
        _ => {}
    }
    for facts in &spec.requirements {
        notes.extend(requirement_rules(file, facts));
    }
    notes
}

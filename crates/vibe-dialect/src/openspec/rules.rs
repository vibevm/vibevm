//! The rules of the edition openspec/2.2 that its grammar cannot express (PROP-082 section 8).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE");

use super::baseline::{CapabilitySpec, requirement::RequirementFacts};
use super::change::delta::{DeltaEntry, EntryKind};
use super::diagnostic;
use crate::diagnostic::{CONFLICTING_OPERATIONS, NEAR_MISS_KEY};

pub fn fold_name(name: &str) -> String {
    let mut folded = String::new();
    for c in name.to_lowercase().chars() {
        if !c.is_whitespace() {
            folded.push(c);
        } else if !folded.ends_with(' ') {
            folded.push(' ');
        }
    }
    folded
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NEAR-MISS-KEY")]
pub fn near_miss_rules(source: &str, entries: &[DeltaEntry], keys: &[String]) -> Vec<Diagnostic> {
    let mut notes = Vec::new();
    let folded: Vec<_> = keys.iter().map(|key| fold_name(key)).collect();
    let mut previous: Option<&DeltaEntry> = None;
    for entry in entries {
        let exclude = previous
            .filter(|p| entry.kind == EntryKind::RenamedTo && p.kind == EntryKind::RenamedFrom)
            .map(|p| &p.key);
        previous = Some(entry);
        let candidates = keys
            .iter()
            .zip(&folded)
            .filter(|(k, _)| Some(*k) != exclude);
        if candidates.clone().any(|(k, _)| k == &entry.key) {
            continue;
        }
        let name = &entry.key;
        let wanted = fold_name(name);
        if let Some((existing, _)) = candidates.into_iter().find(|(_, fold)| **fold == wanted) {
            notes.push(diagnostic(Severity::Error,NEAR_MISS_KEY,format!("requirement name `{name}` differs from the existing requirement `{existing}` only in case or spacing; names are compared exactly"),source,Some((entry.start_line,entry.end_line))));
        }
    }
    notes
}

fn label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Added => "ADDED",
        EntryKind::Modified => "MODIFIED",
        EntryKind::Removed => "REMOVED",
        EntryKind::RenamedFrom => "RENAMED FROM",
        EntryKind::RenamedTo => "RENAMED TO",
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-DELTA-CONFLICTS")]
pub fn conflict_rules(source: &str, entries: &[DeltaEntry]) -> Vec<Diagnostic> {
    use EntryKind::{Added, Modified, Removed, RenamedFrom, RenamedTo};
    const RELATIONS: [(EntryKind, EntryKind); 10] = [
        (Added, Modified),
        (Added, Removed),
        (Modified, Removed),
        (Modified, RenamedFrom),
        (Added, RenamedTo),
        (Removed, RenamedFrom),
        (Modified, RenamedTo),
        (Removed, RenamedTo),
        (Added, RenamedFrom),
        (RenamedTo, RenamedFrom),
    ];
    let mut notes = Vec::new();
    let folded: Vec<_> = entries.iter().map(|e| fold_name(&e.key)).collect();
    for (i, a) in entries.iter().enumerate() {
        for (j, b) in entries.iter().enumerate().skip(i + 1) {
            if folded[i] != folded[j] {
                continue;
            }
            for (first, second) in RELATIONS {
                let key = if (a.kind, b.kind) == (first, second) {
                    &a.key
                } else if (b.kind, a.kind) == (first, second) {
                    &b.key
                } else {
                    continue;
                };
                if (first, second) != (Removed, RenamedFrom) && a.key != b.key {
                    break;
                }
                if (first, second) == (RenamedTo, RenamedFrom)
                    && (a.start_line, a.end_line) == (b.start_line, b.end_line)
                {
                    break;
                }
                let span = (a.start_line.min(b.start_line), a.end_line.max(b.end_line));
                notes.push(diagnostic(Severity::Error,CONFLICTING_OPERATIONS,format!("`{}` and `{}` of this delta spec both name requirement `{key}`; one change cannot do both",label(first),label(second)),source,Some(span)));
                break;
            }
        }
    }
    notes
}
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

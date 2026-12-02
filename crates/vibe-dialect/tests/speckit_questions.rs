//! The questions of a feature: markers and clarifications of spec.md
//! (PROP-083 section 5).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#QUESTIONS-OF-THE-FEATURE");

use vibe_dialect::{
    Diagnostic, Lowered, LoweredQuestion, QuestionState, Severity, SourceFile, SourceTree, UnitRef,
    recipe,
};

const SOURCE: &str = "specs/009-sso/spec.md";

const SPEC: &str = concat!(
    "# Feature Specification: SSO [NEEDS CLARIFICATION: product name]\n",
    "\n",
    "## Clarifications\n",
    "\n",
    "- Q: Which identity provider? \u{2192} A: The company provider.\n",
    "\n",
    "### Session 2026-11-29\n",
    "\n",
    "- Q: How long is a session? \u{2192} A: 8 hours. [NEEDS CLARIFICATION: idle limit]\n",
    "- Q: Remember devices? -> A: no.\n",
    "\n",
    "## User Scenarios & Testing *(mandatory)*\n",
    "\n",
    "### User Story 1 - Sign in once (Priority: P1)\n",
    "\n",
    "A user signs in through [NEEDS CLARIFICATION: which portal].\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "1. **Given** a user, **When** they open the app, **Then** they are signed in [NEEDS CLARIFICATION: silently?].\n",
    "\n",
    "## Requirements *(mandatory)*\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST accept [NEEDS CLARIFICATION: SAML or OIDC] and [NEEDS CLARIFICATION]. [NEEDS CLARIFICATION: ]\n",
    "\n",
    "```text\n",
    "[NEEDS CLARIFICATION: inside a fence]\n",
    "```\n",
);

fn lower(files: &[(&str, &str)]) -> Lowered {
    let tree = SourceTree {
        files: files
            .iter()
            .map(|(path, text)| SourceFile {
                path: (*path).to_string(),
                bytes: text.as_bytes().to_vec(),
            })
            .collect(),
    };
    recipe("speckit", "1.4")
        .expect("speckit/1.4 is registered")
        .lower(&tree)
}

fn open(id: &str, text: &str, unit: Option<&str>, line: u32) -> LoweredQuestion {
    LoweredQuestion {
        id: id.to_string(),
        text: text.to_string(),
        state: QuestionState::Open,
        answer: None,
        session: None,
        about: UnitRef {
            document: "009-sso/spec".to_string(),
            id: unit.map(str::to_string),
        },
        source: SOURCE.to_string(),
        line,
    }
}

fn answered(
    id: &str,
    text: &str,
    answer: &str,
    session: Option<&str>,
    line: u32,
) -> LoweredQuestion {
    LoweredQuestion {
        id: id.to_string(),
        text: text.to_string(),
        state: QuestionState::Answered,
        answer: Some(answer.to_string()),
        session: session.map(str::to_string),
        about: UnitRef {
            document: "009-sso/spec".to_string(),
            id: None,
        },
        source: SOURCE.to_string(),
        line,
    }
}

fn warning(line: u32, message: &str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        code: "unsupported-construct",
        message: message.to_string(),
        file: Some(SOURCE.to_string()),
        start_line: Some(line),
        end_line: Some(line),
        address: None,
        fix: None,
    }
}

#[test]
fn markers_and_clarifications_become_questions_in_source_order() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    assert_eq!(lowered.changes.len(), 1);
    assert_eq!(
        lowered.changes[0].questions,
        vec![
            open("q-1", "product name", None, 1),
            answered(
                "q-2",
                "Which identity provider?",
                "The company provider.",
                None,
                5
            ),
            answered(
                "q-3",
                "How long is a session?",
                "8 hours. [NEEDS CLARIFICATION: idle limit]",
                Some("2026-11-29"),
                9
            ),
            open("q-4", "idle limit", None, 9),
            open("q-5", "which portal", Some("US1"), 16),
            open("q-6", "silently?", Some("US1-AC1"), 20),
            open("q-7", "SAML or OIDC", Some("FR-001"), 26),
        ]
    );
    assert_eq!(
        lowered.diagnostics,
        vec![
            warning(
                10,
                "line 10 starts like a clarification but does not match `- Q: <question> \u{2192} A: <answer>`; no question is recorded"
            ),
            warning(
                26,
                "line 26 holds `[NEEDS CLARIFICATION` without a complete `[NEEDS CLARIFICATION: <question>]`; no question is recorded"
            ),
        ]
    );
}

#[test]
fn markers_outside_spec_md_give_no_question() {
    let lowered = lower(&[
        (
            "specs/010-plain/plan.md",
            "# Plan\n\nNEEDS CLARIFICATION [NEEDS CLARIFICATION: not here]\n",
        ),
        (
            "specs/010-plain/tasks.md",
            "- [ ] T001 Ask [NEEDS CLARIFICATION: not here either]\n",
        ),
    ]);
    assert_eq!(lowered.changes.len(), 1);
    assert!(lowered.changes[0].questions.is_empty());
    assert!(lowered.diagnostics.is_empty());
}

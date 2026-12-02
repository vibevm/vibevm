//! The baseline rules of the recipe openspec/2.2 (PROP-082 section 8).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE");

use vibe_dialect::{
    Diagnostic, Lowered, Severity, SourceFile, SourceTree, openspec::rules::has_modal_word, recipe,
};

fn lower(files: &[(&str, &str)]) -> Lowered {
    recipe("openspec", "2.2").unwrap().lower(&SourceTree {
        files: files
            .iter()
            .map(|&(path, text)| SourceFile {
                path: path.into(),
                bytes: text.as_bytes().into(),
            })
            .collect(),
    })
}

type Row<'a> = (
    &'a str,
    Severity,
    &'a str,
    Option<u32>,
    Option<u32>,
    &'a str,
);
fn rows(diagnostics: &[Diagnostic]) -> Vec<Row<'_>> {
    diagnostics
        .iter()
        .map(|d| {
            (
                d.file.as_deref().unwrap(),
                d.severity,
                d.code,
                d.start_line,
                d.end_line,
                d.message.as_str(),
            )
        })
        .collect()
}

#[test]
fn requirement_rules_name_each_requirement() {
    use Severity::{Error, Warning};
    let file = "specs/rules/spec.md";
    let result = lower(&[("specs/session/spec.md", SESSION), (file, RULES)]);
    assert_eq!(
        rows(&result.diagnostics),
        [
            (
                file,
                Warning,
                "no-modal-word",
                Some(9),
                Some(13),
                "requirement `Silent` should contain SHALL or MUST"
            ),
            (
                file,
                Error,
                "unsupported-construct",
                Some(15),
                Some(18),
                "requirement `Empty` has no text; state it in a sentence with SHALL or MUST"
            ),
            (
                file,
                Error,
                "no-scenario",
                Some(20),
                Some(21),
                "requirement `Lonely` has no scenario; add a `####` heading with a body below it"
            ),
            (
                file,
                Warning,
                "no-modal-word",
                Some(23),
                Some(27),
                "requirement `Shallow` should contain SHALL or MUST"
            )
        ]
    );
}

#[test]
fn section_rules_name_the_heading_lines() {
    use Severity::{Error, Warning};
    let (a, b, c) = ("specs/a/spec.md", "specs/b/spec.md", "specs/c/spec.md");
    let result = lower(&[
        (a, "# X\n\nText.\n"),
        (b, "## Purpose\n\n## Requirements\n\nNo requirement here.\n"),
        (
            c,
            "## Purpose\nToo short.\n## Requirements\n### Requirement: A\nThe system SHALL a.\n#### Scenario: S\n- ok\n",
        ),
    ]);
    assert_eq!(
        rows(&result.diagnostics),
        [
            (
                a,
                Error,
                "unsupported-construct",
                None,
                None,
                "this capability spec has no `## Purpose` section"
            ),
            (
                a,
                Error,
                "unsupported-construct",
                None,
                None,
                "this capability spec has no `## Requirements` section"
            ),
            (
                b,
                Error,
                "unsupported-construct",
                Some(1),
                Some(1),
                "the Purpose section of this capability spec is empty"
            ),
            (
                b,
                Error,
                "unsupported-construct",
                Some(3),
                Some(3),
                "the Requirements section of this capability spec holds no requirement"
            ),
            (
                c,
                Warning,
                "short-purpose",
                Some(1),
                Some(2),
                "the Purpose has 10 characters; describe the capability in at least 50"
            )
        ]
    );
    for s in ["x SHALL y", "MUST.", "éMUSTβ", "\nSHALL\n"] {
        assert!(has_modal_word(s), "{s}");
    }
    for s in ["SHALL_NOT", "eMUST", "MUST1", "SH\nALL"] {
        assert!(!has_modal_word(s), "{s}");
    }
}

#[test]
fn purpose_length_counts_unicode_scalars() {
    let file = "specs/session/spec.md";
    let purpose = "Sessions keep a user signed in between requests and end when the user is away.";
    for n in [49, 50] {
        let source = SESSION.replace(purpose, &"é".repeat(n));
        let result = lower(&[(file, &source)]);
        if n == 49 {
            assert_eq!(
                rows(&result.diagnostics),
                [(
                    file,
                    Severity::Warning,
                    "short-purpose",
                    Some(3),
                    Some(5),
                    "the Purpose has 49 characters; describe the capability in at least 50"
                )]
            );
        } else {
            assert!(result.diagnostics.is_empty());
        }
    }
}

const SESSION: &str = r###"# Session

## Purpose

Sessions keep a user signed in between requests and end when the user is away.

## Requirements

### Requirement: Idle timeout

The system SHALL end a session after 15 minutes without activity.

#### Scenario: Active session is kept

- **WHEN** a request arrives within 15 minutes
- **THEN** the session stays open

#### Scenario: Session ends when idle

- **WHEN** no request arrives for 15 minutes
- **THEN** the session is closed
"###;

const RULES: &str = r###"# Rules

## Purpose

This capability exists to show every rule of the edition at once.

## Requirements

### Requirement: Silent
The system logs in.

#### Scenario: Works
- ok

### Requirement: Empty

#### Scenario: Has body
- ok

### Requirement: Lonely
The system SHALL stay alone.

### Requirement: Shallow
The system SHALLOW does not count, nor does MUSTARD or must.

#### Scenario: S
- ok
"###;

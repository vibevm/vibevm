//! One capability spec lowered to its document (PROP-082 section 3).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-TITLE");

use super::*;
use crate::diagnostic::Severity;
use crate::openspec::lex::lex;
use vibe_specdoc::to_xml;

fn origins(spec: &CapabilitySpec) -> Vec<(String, u32, u32)> {
    assert!(spec.units.iter().all(|u| u.attrs.is_empty()));
    spec.units
        .iter()
        .map(|u| (u.id.clone(), u.start_line, u.end_line))
        .collect()
}

type DiagnosticSummary<'a> = (Severity, &'a str, Option<u32>, Option<u32>);
fn summary(d: &[Diagnostic]) -> Vec<DiagnosticSummary<'_>> {
    let mut rows: Vec<_> = d
        .iter()
        .map(|d| (d.severity, d.code, d.start_line, d.end_line))
        .collect();
    rows.sort_by_key(|row| (row.2, row.1));
    rows
}

#[test]
fn the_opening_example_lowers_to_the_documented_document() {
    let (spec, d) = lower_capability_spec(
        &lex(SESSION.as_bytes()).unwrap(),
        "specs/session/spec.md",
        "session",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(
        origins(&spec),
        [
            ("Purpose".into(), 3, 5),
            ("Requirements".into(), 7, 21),
            ("Idle_timeout".into(), 9, 21),
            ("Idle_timeout-s-Active_session_is_kept".into(), 13, 16),
            ("Idle_timeout-s-Session_ends_when_idle".into(), 18, 21)
        ]
    );
    assert_eq!(
        spec.purpose,
        Some(PurposeFacts {
            start_line: 3,
            end_line: 5,
            text: "Sessions keep a user signed in between requests and end when the user is away."
                .into()
        })
    );
    assert_eq!(spec.requirements_lines, Some((7, 21)));
    assert_eq!(spec.requirements.len(), 1);
    assert_eq!(spec.requirements[0].key, "Idle timeout");
    let xml = to_xml(&spec.doc);
    assert_eq!(xml, SESSION_XML);
    assert_eq!(vibe_specdoc::from_xml(&xml).unwrap(), spec.doc);
}

#[test]
fn sections_keys_and_text_outside_units() {
    let file = "specs/platform/login/spec.md";
    let (spec, d) = lower_capability_spec(&lex(MESSY.as_bytes()).unwrap(), file, "platform/login");
    assert_eq!(
        origins(&spec),
        [
            ("Purpose".into(), 4, 7),
            ("Requirements".into(), 9, 24),
            ("Login".into(), 18, 21),
            ("Login-s-Works".into(), 20, 21)
        ]
    );
    assert_eq!(
        spec.purpose.unwrap().text,
        "Login keeps people in.\n### Requirement: Inside purpose"
    );
    assert_eq!(spec.requirements_lines, Some((9, 24)));
    assert_eq!(spec.requirements.len(), 1);
    assert_eq!(spec.requirements[0].key, "Login");
    assert_eq!(spec.requirements[0].text, "The system SHALL log in.");
    assert!(d.iter().all(|d| d.file.as_deref() == Some(file)));
    assert_eq!(
        summary(&d),
        [
            (Severity::Error, "unsupported-construct", Some(2), Some(2)),
            (Severity::Error, "unsupported-construct", Some(7), Some(7)),
            (
                Severity::Warning,
                "unsupported-construct",
                Some(12),
                Some(13)
            ),
            (Severity::Error, "invalid-key", Some(15), Some(16)),
            (Severity::Error, "duplicate-key", Some(23), Some(24)),
            (Severity::Error, "unsupported-construct", Some(26), Some(26)),
            (Severity::Error, "unsupported-construct", Some(29), Some(29))
        ]
    );
    assert_eq!(
        d.iter()
            .find(|d| d.code == "duplicate-key")
            .unwrap()
            .message,
        "requirement `Login` appears twice in this capability spec; the later block is not read as a requirement"
    );
    let xml = to_xml(&spec.doc);
    assert_eq!(xml, MESSY_XML);
    assert_eq!(vibe_specdoc::from_xml(&xml).unwrap(), spec.doc);
}

#[test]
fn a_file_without_sections() {
    let (spec, d) = lower_capability_spec(
        &lex(NO_SECTIONS.as_bytes()).unwrap(),
        "specs/a/b/spec.md",
        "a/b",
    );
    assert!(origins(&spec).is_empty());
    assert_eq!(spec.purpose, None);
    assert_eq!(spec.requirements_lines, None);
    assert!(spec.requirements.is_empty());
    assert_eq!(
        summary(&d),
        [(Severity::Error, "unsupported-construct", Some(3), Some(3))]
    );
    assert_eq!(to_xml(&spec.doc), NO_SECTIONS_XML);
}

#[test]
fn named_boundaries() {
    for (line, name) in [
        ("## Purpose", "Purpose"),
        ("##   purpose  ##  ", "Purpose"),
        ("## REQUIREMENTS", "Requirements"),
    ] {
        assert!(is_named_boundary(line, name), "{line}");
    }
    for line in [
        "## Purposes",
        "## Purpose #x",
        "### Purpose",
        "##Purpose",
        "## Purpose\u{a0}##",
    ] {
        assert!(!is_named_boundary(line, "Purpose"), "{line}");
    }
    assert_eq!(section_title("## Purpose ##"), "Purpose");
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

const MESSY: &str = r###"Intro text.
### Requirement: Too early

## Purpose ##

Login keeps people in.
### Requirement: Inside purpose

## Requirements

Preface.
### Notes
Loose note.

### Requirement: Purpose
Body of a refused key.

### Requirement: Login
The system SHALL log in.
#### Scenario: Works
- ok

### Requirement: Login
The system SHALL log in twice.

## purpose
Second purpose text.

## ADDED Requirements
Misplaced delta.

## Notes
Plain notes.
"###;

const NO_SECTIONS: &str = r###"# Title ##

### Requirement: Nowhere
Text.
"###;

const SESSION_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Session</title>
  <Purpose title="Purpose" label="openspec:purpose">
    <p>Sessions keep a user signed in between requests and end when the user is away.</p>
  </Purpose>
  <Requirements title="Requirements">
    <Idle_timeout title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 15 minutes without activity.</p>
      <Idle_timeout-s-Active_session_is_kept title="Active session is kept" kind="scenario" key="Active session is kept">
        <list ordered="false">
          <item>**WHEN** a request arrives within 15 minutes</item>
          <item>**THEN** the session stays open</item>
        </list>
      </Idle_timeout-s-Active_session_is_kept>
      <Idle_timeout-s-Session_ends_when_idle title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <list ordered="false">
          <item>**WHEN** no request arrives for 15 minutes</item>
          <item>**THEN** the session is closed</item>
        </list>
      </Idle_timeout-s-Session_ends_when_idle>
    </Idle_timeout>
  </Requirements>
</spec>
"###;

const MESSY_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>login</title>
  <p>Intro text.</p>
  <fence lang="text">### Requirement: Too early</fence>
  <Purpose title="Purpose" label="openspec:purpose">
    <p>Login keeps people in.</p>
    <fence lang="text">### Requirement: Inside purpose</fence>
  </Purpose>
  <Requirements title="Requirements">
    <p>Preface.</p>
    <fence lang="text">### Notes</fence>
    <p>Loose note.</p>
    <fence lang="text">### Requirement: Purpose</fence>
    <p>Body of a refused key.</p>
    <fence lang="text">### Requirement: Login</fence>
    <p>The system SHALL log in twice.</p>
    <Login title="Login" kind="req" key="Login">
      <p>The system SHALL log in.</p>
      <Login-s-Works title="Works" kind="scenario" key="Works">
        <list ordered="false">
          <item>ok</item>
        </list>
      </Login-s-Works>
    </Login>
  </Requirements>
  <section title="purpose">
    <p>Second purpose text.</p>
  </section>
  <section title="ADDED Requirements">
    <p>Misplaced delta.</p>
  </section>
  <section title="Notes">
    <p>Plain notes.</p>
  </section>
</spec>
"###;

const NO_SECTIONS_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Title</title>
  <fence lang="text">### Requirement: Nowhere</fence>
  <p>Text.</p>
</spec>
"###;

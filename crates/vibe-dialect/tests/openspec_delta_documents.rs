//! Delta documents and the text rules of delta specs (PROP-082 section 5).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT");

use vibe_dialect::{
    Lowered, Severity, SourceFile, SourceTree, Space,
    openspec::{
        change::{
            delta::read_delta_spec,
            document::{is_loose_delta_heading, new_capability_purpose},
        },
        lex::lex,
    },
    recipe,
};
use vibe_specdoc::{from_xml, to_xml};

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

#[test]
fn delta_specs_become_change_documents() {
    let source = "changes/shorten-idle-timeout/specs/session/spec.md";
    let r = lower(&[("specs/session/spec.md", SESSION), (source, SHORTEN)]);
    assert!(r.diagnostics.is_empty());
    assert_eq!(r.documents.len(), 2);
    assert_eq!(
        (r.documents[1].path.as_str(), r.documents[1].space),
        ("session", Space::Baseline)
    );
    let doc = &r.documents[0];
    assert_eq!(doc.path, "changes/shorten-idle-timeout/session");
    assert_eq!(doc.space, Space::Change);
    assert_eq!(doc.change.as_deref(), Some("shorten-idle-timeout"));
    assert_eq!(doc.source, source);
    assert_eq!(
        doc.units
            .iter()
            .map(|u| (u.id.as_str(), u.start_line, u.end_line))
            .collect::<Vec<_>>(),
        [
            ("Idle_timeout", 3, 15),
            ("Idle_timeout-s-Active_session_is_kept", 7, 10),
            ("Idle_timeout-s-Session_ends_when_idle", 12, 15)
        ]
    );
    assert_eq!(to_xml(&doc.doc), EXPECTED_XML);
    assert_eq!(from_xml(EXPECTED_XML).unwrap(), doc.doc);
    let losing = "specs/changes/notes/other/spec.md";
    let winning = "changes/notes/specs/other/spec.md";
    let r = lower(&[
        (losing, SESSION),
        (
            winning,
            "## ADDED Requirements\n### Requirement: X\nThe system SHALL x.\n#### Scenario: S\n- ok\n",
        ),
    ]);
    assert_eq!(r.documents.len(), 1);
    assert_eq!(
        (&*r.documents[0].path, &*r.documents[0].source),
        ("changes/notes/other", winning)
    );
    assert_eq!(r.changes[0].operations.len(), 1);
    assert_eq!(r.changes[0].operations[0].id, "op-add-149c4559fc20");
    assert_eq!(r.diagnostics.len(), 1);
    let d = &r.diagnostics[0];
    assert_eq!(
        (
            d.file.as_deref(),
            d.severity,
            d.code,
            d.start_line,
            d.end_line
        ),
        (
            Some(losing),
            Severity::Error,
            "unsupported-construct",
            None,
            None
        )
    );
    assert_eq!(
        d.message,
        "the document path `changes/notes/other` collides with the document of `changes/notes/specs/other/spec.md` when letter case is ignored, so this file gives no document"
    );
}

#[test]
fn text_rules_of_delta_specs() {
    use Severity::{Error, Warning};
    let m = "changes/mixed/specs/session/spec.md";
    let other = "changes/notes/specs/other/spec.md";
    let direct = "changes/notes/specs/spec.md";
    let notes = "changes/notes/specs/third/notes.md";
    let third = "changes/notes/specs/third/spec.md";
    let purpose = "Only a purpose here, long enough to be used for a new capability spec.";
    let text = format!("# Other\n\n## Purpose\n{purpose}\n");
    let r = lower(&[
        ("specs/session/spec.md", SESSION),
        (m, MIXED),
        (other, &text),
        (
            third,
            "## Purpose\n<!-- comment -->\n## ADDED Requirements\n### Requirement: Third\nThe system SHALL exist.\n#### Scenario: S\n- ok\n",
        ),
        (direct, "## ADDED Requirements\n"),
        (notes, "## added   requirements\n"),
        (
            "changes/notes/specs/third/readme.txt",
            "## ADDED Requirements\n",
        ),
    ]);
    let u = "this text of the delta spec belongs to no ADDED, MODIFIED, REMOVED or RENAMED entry, so it is not applied";
    let rows: Vec<_> = r
        .diagnostics
        .iter()
        .map(|d| {
            assert_eq!(d.code, "unsupported-construct");
            (
                d.file.as_deref().unwrap(),
                d.severity,
                d.start_line,
                d.end_line,
                d.message.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                m,
                Warning,
                Some(1),
                Some(1),
                "this introduction is not applied to any requirement; move the rationale to proposal.md or design.md"
            ),
            (m, Warning, Some(4), Some(6), u),
            (m, Warning, Some(9), Some(9), u),
            (
                m,
                Error,
                Some(15),
                Some(17),
                "requirements under `## DEPRECATED Requirements` are not applied; only the ADDED, MODIFIED, REMOVED and RENAMED Requirements sections are"
            ),
            (m, Warning, Some(19), Some(20), u),
            (m, Warning, Some(23), Some(23), u),
            (
                other,
                Error,
                None,
                None,
                "this delta spec holds no ADDED, MODIFIED, REMOVED or RENAMED entry, so nothing of it would be applied"
            ),
            (
                direct,
                Error,
                None,
                None,
                "`changes/notes/specs/spec.md` is not read as a delta spec; move it to specs/<capability>/spec.md"
            ),
            (
                notes,
                Error,
                None,
                None,
                "`changes/notes/specs/third/notes.md` is not read as a delta spec; move it to specs/<capability>/spec.md"
            ),
            (
                third,
                Warning,
                Some(1),
                Some(2),
                "the Purpose of this delta spec cannot become the Purpose of the new capability spec, so a placeholder takes its place"
            )
        ]
    );
    let ops = &r
        .changes
        .iter()
        .find(|c| c.name == "mixed")
        .unwrap()
        .operations;
    assert_eq!(
        ops.iter()
            .map(|op| (
                op.id.as_str(),
                op.target.as_str(),
                op.to_key.as_deref(),
                op.start_line,
                op.end_line
            ))
            .collect::<Vec<_>>(),
        [
            ("op-add-7903a68b526f", "Fresh", None, 10, 13),
            (
                "op-rename-0d94d121ffdf",
                "Fresh_start",
                Some("Fresher start"),
                24,
                25
            )
        ]
    );
    let doc = r
        .documents
        .iter()
        .find(|d| d.path == "changes/notes/other")
        .unwrap();
    assert_eq!(doc.doc.title.as_ref().unwrap().text, "Other");
    assert!(doc.doc.sections.is_empty() && doc.units.is_empty());
    let spec = read_delta_spec(
        "other",
        other,
        lex(text.as_bytes()).unwrap(),
        &mut Vec::new(),
    );
    assert_eq!(new_capability_purpose(&spec).as_deref(), Some(purpose));
    for line in ["## added   requirements", "##  REMOVED\tRequirements ##"] {
        assert!(is_loose_delta_heading(line));
    }
    for line in ["## ADDED Requirement", "### ADDED Requirements"] {
        assert!(!is_loose_delta_heading(line));
    }
}

#[test]
fn added_payload_wins_even_when_modified_comes_first() {
    let text = "## MODIFIED Requirements\n### Requirement: Shared\nMUST replace.\n#### Scenario: Old\n- old\n### Requirement: Separate\nMUST stay.\n#### Scenario: S\n- ok\n## ADDED Requirements\n### Requirement: Shared\nMUST add.\n#### Scenario: New\n- new\n";
    let r = lower(&[("changes/x/specs/sample/spec.md", text)]);
    let doc = &r.documents[0];
    assert_eq!(r.changes[0].operations.len(), 3);
    assert_eq!(
        doc.doc
            .sections
            .iter()
            .map(|s| s.title.as_str())
            .collect::<Vec<_>>(),
        ["ADDED Requirements", "MODIFIED Requirements"]
    );
    assert_eq!(
        doc.units
            .iter()
            .map(|u| (u.id.as_str(), u.start_line))
            .collect::<Vec<_>>(),
        [
            ("Shared", 11),
            ("Shared-s-New", 13),
            ("Separate", 6),
            ("Separate-s-S", 8)
        ]
    );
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

const SHORTEN: &str = r###"## MODIFIED Requirements

### Requirement: Idle timeout

The system SHALL end a session after 10 minutes without activity.

#### Scenario: Active session is kept

- **WHEN** a request arrives within 10 minutes
- **THEN** the session stays open

#### Scenario: Session ends when idle

- **WHEN** no request arrives for 10 minutes
- **THEN** the session is closed
"###;

const EXPECTED_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>session</title>
  <section title="MODIFIED Requirements">
    <Idle_timeout title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 10 minutes without activity.</p>
      <Idle_timeout-s-Active_session_is_kept title="Active session is kept" kind="scenario" key="Active session is kept">
        <list ordered="false">
          <item>**WHEN** a request arrives within 10 minutes</item>
          <item>**THEN** the session stays open</item>
        </list>
      </Idle_timeout-s-Active_session_is_kept>
      <Idle_timeout-s-Session_ends_when_idle title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <list ordered="false">
          <item>**WHEN** no request arrives for 10 minutes</item>
          <item>**THEN** the session is closed</item>
        </list>
      </Idle_timeout-s-Session_ends_when_idle>
    </Idle_timeout>
  </section>
</spec>
"###;

const MIXED: &str = r###"Stray intro text.
# Notes delta

## Purpose

This purpose is not used because the capability exists.

## ADDED Requirements
Text before the first header.
### Requirement: Fresh
The system SHALL be fresh.
#### Scenario: S
- ok

## DEPRECATED Requirements
### Requirement: Old
The system SHALL be old.

## Notes
Free notes.

## RENAMED Requirements
A line that is neither FROM nor TO.
- FROM: ### Requirement: Fresh start
- TO: ### Requirement: Fresher start
"###;

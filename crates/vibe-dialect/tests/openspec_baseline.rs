//! The recipe openspec/2.2 on capability specs (PROP-082 section 3).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-DISCOVERY");

use vibe_dialect::{AreaPath, Severity, SourceFile, SourceTree, Space, area, recipe, recipes};
use vibe_specdoc::{from_xml, to_xml};

fn tree(files: &[(&str, &[u8])]) -> SourceTree {
    SourceTree {
        files: files
            .iter()
            .map(|&(path, bytes)| SourceFile {
                path: path.into(),
                bytes: bytes.into(),
            })
            .collect(),
    }
}

#[test]
fn the_registry_holds_openspec_2_2() {
    assert_eq!(
        recipe("openspec", "2.2").unwrap().id().to_string(),
        "openspec/2.2#1"
    );
    assert!(
        recipes()
            .iter()
            .any(|id| id.to_string() == "openspec/2.2#1")
    );
    assert_eq!(area("openspec", "2.2"), Some(&[AreaPath::All][..]));
}

#[test]
fn the_opening_example_lowers_through_the_recipe() {
    let mut input = tree(&[
        ("specs/session/spec.md", SESSION.as_bytes()),
        ("specs/spec.md", b"# Not a capability\n"),
        ("specs/session/notes.md", b"notes\n"),
        ("project.md", b"# Project\n"),
        ("specs/.hidden/x/spec.md", SESSION.as_bytes()),
    ]);
    let recipe = recipe("openspec", "2.2").unwrap();
    let lowered = recipe.lower(&input);
    assert!(lowered.diagnostics.is_empty());
    assert!(lowered.changes.is_empty());
    assert_eq!(lowered.documents.len(), 1);
    let doc = &lowered.documents[0];
    assert_eq!(doc.path, "session");
    assert_eq!(doc.space, Space::Baseline);
    assert_eq!(doc.change, None);
    assert_eq!(doc.source, "specs/session/spec.md");
    assert_eq!(to_xml(&doc.doc), SESSION_XML);
    assert_eq!(from_xml(SESSION_XML).unwrap(), doc.doc);
    assert!(doc.units.iter().all(|u| u.attrs.is_empty()));
    assert_eq!(
        doc.units
            .iter()
            .map(|u| (u.id.as_str(), u.start_line, u.end_line))
            .collect::<Vec<_>>(),
        [
            ("Purpose", 3, 5),
            ("Requirements", 7, 21),
            ("Idle_timeout", 9, 21),
            ("Idle_timeout-s-Active_session_is_kept", 13, 16),
            ("Idle_timeout-s-Session_ends_when_idle", 18, 21)
        ]
    );
    input.files.reverse();
    assert_eq!(recipe.lower(&input), lowered);
}

#[test]
fn refused_and_colliding_files() {
    let mut input = tree(&[
        ("specs/bad/spec.md", &[0xff, 0xfe]),
        ("specs/auth/spec.md", SESSION.as_bytes()),
        ("specs/PROP-12-x/spec.md", SESSION.as_bytes()),
        ("specs/Auth/spec.md", SESSION.as_bytes()),
    ]);
    let recipe = recipe("openspec", "2.2").unwrap();
    let lowered = recipe.lower(&input);
    assert_eq!(lowered.documents.len(), 1);
    assert_eq!(lowered.documents[0].path, "Auth");
    assert_eq!(lowered.documents[0].source, "specs/Auth/spec.md");
    let messages: Vec<_> = lowered
        .diagnostics
        .iter()
        .map(|d| {
            assert_eq!(d.severity, Severity::Error);
            assert_eq!(d.code, "unsupported-construct");
            assert_eq!((d.start_line, d.end_line), (None, None));
            (d.file.as_deref(), d.message.as_str())
        })
        .collect();
    assert_eq!(
        messages,
        [
            (
                Some("specs/PROP-12-x/spec.md"),
                "the capability path `PROP-12-x` cannot be a document path, so this file is not lowered"
            ),
            (
                Some("specs/auth/spec.md"),
                "the document path `auth` collides with the document of `specs/Auth/spec.md` when letter case is ignored, so this file gives no document"
            ),
            (
                Some("specs/bad/spec.md"),
                "this file is not valid UTF-8, so it is not lowered"
            )
        ]
    );
    input.files.reverse();
    assert_eq!(recipe.lower(&input), lowered);
}

#[test]
fn nested_paths_are_sorted_by_document_and_only_the_leaf_is_reserved() {
    let result = recipe("openspec", "2.2").unwrap().lower(&tree(&[
        ("specs/platform/session-layout/spec.md", SESSION.as_bytes()),
        ("specs/platform/spec.md", SESSION.as_bytes()),
        ("specs/FEAT-7-parent/9.x_y/spec.md", SESSION.as_bytes()),
        ("specs/platform/FEAT-7-x/spec.md", b""),
        ("specs/platform/.hidden/spec.md", &[0xff]),
        ("changes/test/specs/platform/spec.md", &[0xff]),
    ]));
    let paths: Vec<_> = result.documents.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(
        paths,
        ["FEAT-7-parent/9.x_y", "platform", "platform/session-layout"]
    );
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics[0].file.as_deref(),
        Some("specs/platform/FEAT-7-x/spec.md")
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

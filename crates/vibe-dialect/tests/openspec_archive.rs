//! Archived changes of the recipe openspec/2.2 (PROP-082 section 6).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-DISCOVERY");

use vibe_core::manifest::change::OperationClass;
use vibe_dialect::{Lowered, Severity, SourceFile, SourceTree, Space, recipe};
use vibe_specdoc::to_xml;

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
fn archived_changes_are_closed_history() {
    let good = "changes/archive/2026-11-30-shorten-idle-timeout";
    let bad = "changes/archive/2026-12-01-broken";
    let broken_file = format!("{bad}/specs/session/spec.md");
    let r = lower(&[
        ("specs/session/spec.md", SESSION),
        (&format!("{good}/specs/session/spec.md"), SHORTEN),
        (&format!("{good}/proposal.md"), "# Proposal\n"),
        (&format!("{good}/vibe-change.toml"), "schema = 2\n"),
        (
            &broken_file,
            "## MODIFIED Requirements\n### Requirement: Idle Timeout\nThe session ends.\n",
        ),
        ("changes/archive/Bad Name/specs/session/spec.md", SHORTEN),
        ("changes/archive/.hidden/specs/session/spec.md", SHORTEN),
    ]);
    assert_eq!(
        r.changes
            .iter()
            .map(|c| (c.name.as_str(), c.directory.as_str()))
            .collect::<Vec<_>>(),
        [
            ("2026-11-30-shorten-idle-timeout", good),
            ("2026-12-01-broken", bad)
        ]
    );
    for c in &r.changes {
        assert_eq!(c.space, Space::Closed);
        assert!(c.roles.is_empty() && c.questions.is_empty() && c.work_items.is_empty());
        assert_eq!(c.operations.len(), 1);
        assert!(c.operations[0].base.is_none());
    }
    assert_eq!(r.changes[0].operations[0].id, "op-replace-617b4267f15a");
    assert_eq!(r.changes[1].operations[0].class, OperationClass::Replace);
    assert_eq!(r.changes[1].operations[0].target, "Idle_Timeout");
    assert_eq!(
        r.documents
            .iter()
            .map(|d| d.path.as_str())
            .collect::<Vec<_>>(),
        [
            "changes/archive/2026-11-30-shorten-idle-timeout/session",
            "changes/archive/2026-12-01-broken/session",
            "session"
        ]
    );
    let doc = &r.documents[0];
    assert_eq!(doc.space, Space::Closed);
    assert_eq!(
        doc.change.as_deref(),
        Some("2026-11-30-shorten-idle-timeout")
    );
    assert_eq!(to_xml(&doc.doc), SHORTEN_XML);
    let notes: Vec<_> = r
        .diagnostics
        .iter()
        .map(|d| {
            assert_eq!(d.severity, Severity::Info);
            (
                d.file.as_deref().unwrap(),
                d.code,
                d.start_line,
                d.end_line,
                d.message.as_str(),
            )
        })
        .collect();
    assert_eq!(
        notes,
        [
            (
                broken_file.as_str(),
                "no-modal-word",
                Some(2),
                Some(3),
                "requirement `Idle Timeout` should contain SHALL or MUST"
            ),
            (
                broken_file.as_str(),
                "no-scenario",
                Some(2),
                Some(3),
                "requirement `Idle Timeout` has no scenario; add a `####` heading with a body below it"
            ),
            (
                "changes/archive/Bad Name",
                "unsupported-construct",
                None,
                None,
                "the change directory `changes/archive/Bad Name` has a name that cannot be part of a document path, so it is not read"
            )
        ]
    );
}

#[test]
fn an_open_change_and_an_archived_change_may_share_a_name() {
    let r = lower(&[
        ("specs/session/spec.md", SESSION),
        ("changes/x/specs/session/spec.md", SHORTEN),
        ("changes/archive/x/specs/session/spec.md", SHORTEN),
    ]);
    assert_eq!(
        r.changes
            .iter()
            .map(|c| (c.name.as_str(), c.space, c.directory.as_str()))
            .collect::<Vec<_>>(),
        [
            ("x", Space::Closed, "changes/archive/x"),
            ("x", Space::Change, "changes/x")
        ]
    );
    assert_eq!(
        r.documents
            .iter()
            .map(|d| d.path.as_str())
            .collect::<Vec<_>>(),
        ["changes/archive/x/session", "changes/x/session", "session"]
    );
    assert!(r.diagnostics.is_empty());
}

#[test]
fn archive_collision_is_informational_and_preserves_operations() {
    let r = lower(&[
        ("changes/archive/x/specs/Auth/spec.md", SHORTEN),
        ("changes/archive/x/specs/auth/spec.md", SHORTEN),
    ]);
    assert_eq!(r.changes[0].operations.len(), 2);
    assert_eq!(r.documents.len(), 1);
    assert_eq!(r.documents[0].path, "changes/archive/x/Auth");
    assert_eq!(r.diagnostics.len(), 1);
    let d = &r.diagnostics[0];
    assert_eq!(
        (d.severity, d.code, d.file.as_deref()),
        (
            Severity::Info,
            "unsupported-construct",
            Some("changes/archive/x/specs/auth/spec.md")
        )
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

const SHORTEN_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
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

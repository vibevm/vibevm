//! Tombstones derived from the archive by the recipe openspec/2.2 (PROP-082 section 6).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONES-FROM-ARCHIVE");

use std::collections::BTreeMap;
use vibe_dialect::{
    Lowered, SourceFile, SourceTree,
    openspec::archive::{
        Fate::{Removed, RenamedTo},
        fates,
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

fn history() -> Lowered {
    lower(&[
        ("specs/session/spec.md", SESSION_RENAMED),
        (
            "specs/auth/spec.md",
            "# Auth\n\n## Purpose\n\nAuthentication keeps track of who the user is across every request.\n",
        ),
        (
            "changes/archive/2026-01-01-early/specs/session/spec.md",
            "## REMOVED Requirements\n### Requirement: Session timeout\n**Reason**: An older requirement of this name.\n",
        ),
        (
            "changes/archive/2026-11-30-rename-idle-timeout/specs/session/spec.md",
            "## RENAMED Requirements\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n",
        ),
        (
            "changes/archive/2026-12-01-retire/specs/session/spec.md",
            "## REMOVED Requirements\n### Requirement: Legacy grace\n**Reason**: Replaced by \"Session timeout\".\n### Requirement: Remember me\n",
        ),
        (
            "changes/archive/2026-12-02-chain/specs/session/spec.md",
            "## RENAMED Requirements\n- FROM: ### Requirement: Old name\n- TO: ### Requirement: Older name\n",
        ),
        (
            "changes/archive/2026-12-03-chain/specs/session/spec.md",
            "## RENAMED Requirements\n- FROM: ### Requirement: Older name\n- TO: ### Requirement: Session timeout\n",
        ),
        (
            "changes/archive/2026-12-04-auth/specs/auth/spec.md",
            "## RENAMED Requirements\n- FROM: ### Requirement: Token\n- TO: ### Requirement: Session token\n",
        ),
        (
            "changes/archive/2026-12-05-auth/specs/auth/spec.md",
            "## REMOVED Requirements\n### Requirement: Session token\n**Reason**: No tokens any more.\n",
        ),
    ])
}

#[test]
fn tombstones_follow_the_archive() {
    let r = history();
    let doc = |path: &str| r.documents.iter().find(|doc| doc.path == path).unwrap();
    let session = doc("session");
    assert_eq!(to_xml(&session.doc), SESSION_XML);
    assert_eq!(from_xml(SESSION_XML).unwrap(), session.doc);
    assert_eq!(
        session
            .units
            .iter()
            .map(|u| (u.id.as_str(), u.start_line, u.end_line))
            .collect::<Vec<_>>(),
        [
            ("Purpose", 3, 5),
            ("Requirements", 7, 21),
            ("Session_timeout", 9, 21),
            ("Session_timeout-s-Active_session_is_kept", 13, 16),
            ("Session_timeout-s-Session_ends_when_idle", 18, 21)
        ]
    );
    assert_eq!(to_xml(&doc("auth").doc), AUTH_XML);
    assert!(
        doc("changes/archive/2026-11-30-rename-idle-timeout/session")
            .doc
            .sections
            .is_empty()
    );
}

#[test]
fn fates_replay_in_archive_order() {
    let mut changes = history().changes;
    changes.reverse();
    assert_eq!(
        fates("session", &changes),
        BTreeMap::from([
            ("Idle timeout".into(), RenamedTo("Session timeout".into())),
            (
                "Legacy grace".into(),
                Removed(Some("Replaced by \"Session timeout\".".into()))
            ),
            ("Old name".into(), RenamedTo("Session timeout".into())),
            ("Older name".into(), RenamedTo("Session timeout".into())),
            ("Remember me".into(), Removed(None)),
            (
                "Session timeout".into(),
                Removed(Some("An older requirement of this name.".into()))
            )
        ])
    );
    let removed = Removed(Some("No tokens any more.".into()));
    assert_eq!(
        fates("auth", &changes),
        BTreeMap::from([
            ("Session token".into(), removed.clone()),
            ("Token".into(), removed)
        ])
    );
}

#[test]
fn renames_precede_removals_within_one_archive_and_open_changes_do_not_count() {
    let delta = "## REMOVED Requirements\n### Requirement: B\n**Reason**: obsolete\n## RENAMED Requirements\nFROM: ### Requirement: A\nTO: ### Requirement: B\n";
    let r = lower(&[
        ("changes/archive/x/specs/sample/spec.md", delta),
        (
            "changes/y/specs/sample/spec.md",
            "## REMOVED Requirements\n### Requirement: C\n",
        ),
    ]);
    let removed = Removed(Some("obsolete".into()));
    assert_eq!(
        fates("sample", &r.changes),
        BTreeMap::from([("A".into(), removed.clone()), ("B".into(), removed)])
    );
}

const SESSION_RENAMED: &str = r###"# Session

## Purpose

Sessions keep a user signed in between requests and end when the user is away.

## Requirements

### Requirement: Session timeout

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
    <Session_timeout title="Session timeout" kind="req" key="Session timeout">
      <p>The system SHALL end a session after 15 minutes without activity.</p>
      <Session_timeout-s-Active_session_is_kept title="Active session is kept" kind="scenario" key="Active session is kept">
        <list ordered="false">
          <item>**WHEN** a request arrives within 15 minutes</item>
          <item>**THEN** the session stays open</item>
        </list>
      </Session_timeout-s-Active_session_is_kept>
      <Session_timeout-s-Session_ends_when_idle title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <list ordered="false">
          <item>**WHEN** no request arrives for 15 minutes</item>
          <item>**THEN** the session is closed</item>
        </list>
      </Session_timeout-s-Session_ends_when_idle>
    </Session_timeout>
    <Idle_timeout title="Idle timeout" key="Idle timeout">
      <status stage="spec" state="void" ref="#Session_timeout"/>
    </Idle_timeout>
    <Legacy_grace title="Legacy grace" key="Legacy grace">
      <status stage="spec" state="void" comment="Replaced by &apos;Session timeout&apos;."/>
    </Legacy_grace>
    <Old_name title="Old name" key="Old name">
      <status stage="spec" state="void" ref="#Session_timeout"/>
    </Old_name>
    <Older_name title="Older name" key="Older name">
      <status stage="spec" state="void" ref="#Session_timeout"/>
    </Older_name>
    <Remember_me title="Remember me" key="Remember me">
      <status stage="spec" state="void"/>
    </Remember_me>
  </Requirements>
</spec>
"###;

const AUTH_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Auth</title>
  <Purpose title="Purpose" label="openspec:purpose">
    <p>Authentication keeps track of who the user is across every request.</p>
  </Purpose>
  <Session_token title="Session token" key="Session token">
    <status stage="spec" state="void" comment="No tokens any more."/>
  </Session_token>
  <Token title="Token" key="Token">
    <status stage="spec" state="void" comment="No tokens any more."/>
  </Token>
</spec>
"###;

//! One requirement block read into a req unit (PROP-082 section 3).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY");

use super::requirement::*;
use crate::diagnostic::{Diagnostic, Severity};
use crate::openspec::lex::lex;
use vibe_specdoc::doc::SpecDoc;
use vibe_specdoc::{Relation, RelationVerb, to_xml};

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

const REMEMBER: &str = r###"## Requirements

### Requirement: Remember me

**Priority**: high
The system MUST remember a signed-in user for 30 days.
**Refines**: spec://org.acme/policy/common/SESSION#REMEMBER
**References**: not-an-address

#### Scenario: Returning user

- **WHEN** the user returns within 30 days
- **THEN** the user is still signed in

##### Detail

The cookie is renewed.

#### Scenario: Empty

#### Scenario: Returning user

- **WHEN** a second scenario repeats the name

### Notes

A note about sessions.
"###;

const FENCED: &str = r###"### Requirement: Fenced
```text
SHALL inside a fence
```
#### Scenario: S
```text
only a fence
```
#### Scenario:
- **WHEN** x
"###;

const SESSION_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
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
</spec>
"###;

const REMEMBER_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <Remember_me title="Remember me" kind="req" key="Remember me">
    <relates verb="refines" ref="spec://org.acme/policy/common/SESSION#REMEMBER"/>
    <p>**Priority**: high
The system MUST remember a signed-in user for 30 days.</p>
    <p>**References**: not-an-address</p>
    <fence lang="text">#### Scenario: Empty</fence>
    <fence lang="text">#### Scenario: Returning user</fence>
    <list ordered="false">
      <item>**WHEN** a second scenario repeats the name</item>
    </list>
    <fence lang="text">### Notes</fence>
    <p>A note about sessions.</p>
    <Remember_me-s-Returning_user title="Returning user" kind="scenario" key="Returning user">
      <list ordered="false">
        <item>**WHEN** the user returns within 30 days</item>
        <item>**THEN** the user is still signed in</item>
      </list>
      <fence lang="text">##### Detail</fence>
      <p>The cookie is renewed.</p>
    </Remember_me-s-Returning_user>
  </Remember_me>
</spec>
"###;

const FENCED_XML: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <Fenced title="Fenced" kind="req" key="Fenced">
    <fence lang="text">SHALL inside a fence</fence>
    <fence lang="text">#### Scenario:</fence>
    <list ordered="false">
      <item>**WHEN** x</item>
    </list>
    <Fenced-s-S title="S" kind="scenario" key="S">
      <fence lang="text">only a fence</fence>
    </Fenced-s-S>
  </Fenced>
</spec>
"###;

const FILE: &str = "specs/session/spec.md";

fn xml_of(unit: &RequirementUnit) -> String {
    to_xml(&SpecDoc {
        sections: vec![unit.section.clone()],
        ..Default::default()
    })
}

type DiagnosticSummary<'a> = (Severity, &'a str, Option<u32>, Option<u32>);
fn summary(d: &[Diagnostic]) -> Vec<DiagnosticSummary<'_>> {
    let mut result: Vec<_> = d
        .iter()
        .map(|d| (d.severity, d.code, d.start_line, d.end_line))
        .collect();
    result.sort_by_key(|row| (row.2, row.1));
    result
}

fn origins(unit: &RequirementUnit) -> Vec<(&str, u32, u32)> {
    assert!(unit.origins.iter().all(|o| o.attrs.is_empty()));
    unit.origins
        .iter()
        .map(|o| (o.id.as_str(), o.start_line, o.end_line))
        .collect()
}

#[test]
fn session_requirement_reads_into_one_unit_with_two_scenarios() {
    let (unit, d) = read_requirement(
        &lex(SESSION.as_bytes()).unwrap(),
        FILE,
        8..21,
        "Idle timeout",
        "Idle_timeout",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(
        origins(&unit),
        [
            ("Idle_timeout", 9, 21),
            ("Idle_timeout-s-Active_session_is_kept", 13, 16),
            ("Idle_timeout-s-Session_ends_when_idle", 18, 21)
        ]
    );
    assert_eq!(
        unit.facts,
        RequirementFacts {
            key: "Idle timeout".into(),
            text: "The system SHALL end a session after 15 minutes without activity.".into(),
            scenarios: 2,
            start_line: 9,
            end_line: 21
        }
    );
    assert_eq!(xml_of(&unit), SESSION_XML);
}

#[test]
fn relations_metadata_and_extra_text() {
    let (unit, d) = read_requirement(
        &lex(REMEMBER.as_bytes()).unwrap(),
        FILE,
        2..27,
        "Remember me",
        "Remember_me",
    );
    assert_eq!(
        unit.section.relations,
        [Relation {
            verb: RelationVerb::Refines,
            target: "spec://org.acme/policy/common/SESSION#REMEMBER".into()
        }]
    );
    assert_eq!(
        origins(&unit),
        [
            ("Remember_me", 3, 27),
            ("Remember_me-s-Returning_user", 10, 17)
        ]
    );
    assert_eq!(
        unit.facts.text,
        "The system MUST remember a signed-in user for 30 days."
    );
    assert_eq!(unit.facts.scenarios, 1);
    assert_eq!(
        summary(&d),
        [
            (Severity::Warning, "unsupported-construct", Some(8), Some(8)),
            (Severity::Info, "opaque-block", Some(15), Some(15)),
            (
                Severity::Warning,
                "unsupported-construct",
                Some(19),
                Some(19)
            ),
            (Severity::Error, "ambiguous-key", Some(21), Some(23)),
            (
                Severity::Warning,
                "unsupported-construct",
                Some(25),
                Some(27)
            )
        ]
    );
    assert_eq!(
        d.iter()
            .find(|d| d.code == "ambiguous-key")
            .unwrap()
            .message,
        "requirement `Remember me` has two scenarios named `Returning user`; the later one is not read as a scenario"
    );
    assert!(d.iter().all(|d| d.file.as_deref() == Some(FILE)));
    assert_eq!(xml_of(&unit), REMEMBER_XML);
}

#[test]
fn refused_scenario_key_and_fenced_bodies() {
    let (unit, d) = read_requirement(
        &lex(FENCED.as_bytes()).unwrap(),
        FILE,
        0..10,
        "Fenced",
        "Fenced",
    );
    assert!(unit.facts.text.is_empty());
    assert_eq!(unit.facts.scenarios, 1);
    assert_eq!(origins(&unit), [("Fenced", 1, 10), ("Fenced-s-S", 5, 8)]);
    assert_eq!(
        summary(&d),
        [(Severity::Error, "invalid-key", Some(9), Some(10))]
    );
    assert_eq!(xml_of(&unit), FENCED_XML);
}

#[test]
fn relation_and_metadata_lines() {
    for (line, verb, target) in [
        (
            "**Refines**: spec://org.acme/policy/common/SESSION#IDLE-LIMIT",
            RelationVerb::Refines,
            "spec://org.acme/policy/common/SESSION#IDLE-LIMIT",
        ),
        (
            "**Serves**:spec://host/doc#A",
            RelationVerb::Serves,
            "spec://host/doc#A",
        ),
        (
            "**References**: spec://host/doc#A",
            RelationVerb::References,
            "spec://host/doc#A",
        ),
        (
            "**Supersedes**: spec://host/doc#A",
            RelationVerb::Supersedes,
            "spec://host/doc#A",
        ),
    ] {
        assert_eq!(
            relation_line(line),
            RelationLine::Relation(Relation {
                verb,
                target: target.into()
            })
        );
    }
    for line in [
        "**refines**: spec://org.acme/policy/common/SESSION#A",
        "**Priority**: high",
    ] {
        assert_eq!(relation_line(line), RelationLine::NotRelation, "{line}");
    }
    for line in [
        "**Refines**: spec://org.acme/x#A",
        "**Refines**:",
        "**Refines**: spec://org.acme/a/b#C extra",
    ] {
        assert_eq!(relation_line(line), RelationLine::Malformed, "{line}");
    }
    for target in [
        "spec://org.acme/auth@1.2.0/openspec/session#Idle_timeout",
        "spec://org.acme/x/common/A#B.C",
        "spec://host/doc#A",
    ] {
        assert!(is_relation_target(target), "{target}");
    }
    for target in [
        "spec://org.acme/policy/common/SESSION",
        "spec://org.acme/policy/common/SESSION#1A",
        "spec://org.acme/policy/common/SESSION#A..B",
        "spec://org.acme/policy/common/SESSION~r2#A",
        "spec://org.acme/@x/common/A#B",
        "spec://org.acme//common/A#B",
        "spec://org.acme/policy/common/SESSION#A#B",
        "http://org.acme/x/common/A#B",
    ] {
        assert!(!is_relation_target(target), "{target}");
    }
    for line in ["**Priority**: high", "**Refines**: x"] {
        assert!(is_metadata_line(line), "{line}");
    }
    for line in ["****:", "**a*b**: x", "Priority: high"] {
        assert!(!is_metadata_line(line), "{line}");
    }
}

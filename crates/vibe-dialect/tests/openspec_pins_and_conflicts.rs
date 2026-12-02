//! Pins, near misses and conflicts of the recipe openspec/2.2 (PROP-082 sections 7, 8 and 12).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-MATCHING");

use vibe_dialect::openspec::{
    change::delta::{
        DeltaEntry,
        EntryKind::{self, *},
    },
    rules::{conflict_rules, fold_name, near_miss_rules},
};
use vibe_dialect::{
    Severity::{Error, Info, Warning},
    SourceFile, SourceTree, recipe,
};

fn tree(files: &[(&str, &str)]) -> SourceTree {
    SourceTree {
        files: files
            .iter()
            .map(|&(path, text)| SourceFile {
                path: path.into(),
                bytes: text.as_bytes().into(),
            })
            .collect(),
    }
}
const DIGEST: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[test]
fn pins_fill_bases_and_rules_report_names() {
    let bad = "changes/broken-pins/vibe-change.toml";
    let conflict = "changes/conflict/specs/session/spec.md";
    let legacy = "changes/legacy/proposal.md";
    let near = "changes/near/specs/session/spec.md";
    let old = "changes/old-recipe/vibe-change.toml";
    let pinned = "changes/pinned/vibe-change.toml";
    let skipper = "changes/skipper/.openspec.yaml";
    let old_recipe = PINNED.replace("openspec/2.2#1", "openspec/1.9#3");
    let result = recipe("openspec", "2.2").unwrap().lower(&tree(&[
        ("specs/session/spec.md", SESSION),
        ("changes/pinned/specs/session/spec.md", SHORTEN),
        (pinned, PINNED),
        ("changes/old-recipe/specs/session/spec.md", SHORTEN),
        (old, &old_recipe),
        ("changes/broken-pins/specs/session/spec.md", SHORTEN),
        (bad, "schema = 2\nrecipe = \"openspec/2.2#1\"\n"),
        (near, NEAR),
        (conflict, CONFLICT),
        (
            legacy,
            "# Proposal\n\n- **Session**: shorten the idle timeout\n",
        ),
        (skipper, "skip_specs: true\n"),
        ("changes/skipper/specs/session/spec.md", SHORTEN),
    ]));
    for (name, base) in [
        ("pinned", Some(DIGEST)),
        ("old-recipe", None),
        ("broken-pins", None),
        ("skipper", None),
    ] {
        let change = result.changes.iter().find(|c| c.name == name).unwrap();
        let op = change
            .operations
            .iter()
            .find(|op| op.id == "op-replace-617b4267f15a")
            .unwrap();
        assert_eq!(op.base.as_deref(), base);
    }
    let notes = &result.diagnostics;
    let unsupported = "unsupported-construct";
    assert_eq!(
        notes
            .iter()
            .map(|d| (
                d.file.as_deref().unwrap(),
                d.severity,
                d.code,
                d.start_line,
                d.end_line
            ))
            .collect::<Vec<_>>(),
        [
            (bad, Error, unsupported, None, None),
            (conflict, Error, "conflicting-operations", Some(2), Some(9)),
            (legacy, Error, unsupported, Some(3), Some(3)),
            (near, Error, "near-miss-key", Some(2), Some(5)),
            (near, Error, "near-miss-key", Some(7), Some(8)),
            (near, Error, "near-miss-key", Some(7), Some(8)),
            (old, Warning, unsupported, None, None),
            (pinned, Info, unsupported, None, None),
            (skipper, Error, unsupported, Some(1), Some(1))
        ]
    );
    assert!(
        notes[0].message.starts_with(
            "this pins file is refused, so every operation of the change is unpinned: "
        )
    );
    assert!(notes[0].message.contains("unknown-epoch"));
    assert_eq!(
        notes[1].message,
        "`MODIFIED` and `RENAMED TO` of this delta spec both name requirement `Session timeout`; one change cannot do both"
    );
    assert_eq!(
        notes[2].message,
        "proposal.md lists changes as bullets; vibe does not derive operations from them; write delta specs below specs/"
    );
    for (d, name) in notes[3..6]
        .iter()
        .zip(["Idle Timeout", "Idle  timeout", "idle timeout"])
    {
        assert_eq!(
            d.message,
            format!(
                "requirement name `{name}` differs from the existing requirement `Idle timeout` only in case or spacing; names are compared exactly"
            )
        );
    }
    assert_eq!(
        notes[6].message,
        "pins of change `old-recipe` were computed by `openspec/1.9#3`; check the change, then run `vibe change pin old-recipe --refresh`"
    );
    assert_eq!(
        notes[7].message,
        "the pin of `add` `Ghost` in `session` belongs to no operation of the change and is ignored"
    );
    assert_eq!(
        notes[8].message,
        "change `skipper` sets skip_specs but has delta specs; remove one of the two"
    );
}

fn entry(kind: EntryKind, key: &str, start_line: u32, end_line: u32) -> DeltaEntry {
    DeltaEntry {
        kind,
        key: key.into(),
        start_line,
        end_line,
    }
}
#[test]
fn conflict_relations() {
    for (entries, first, second, key) in [
        (
            vec![entry(Added, "A", 1, 1), entry(Modified, "A", 2, 2)],
            "ADDED",
            "MODIFIED",
            "A",
        ),
        (
            vec![
                entry(Removed, "Old Name", 1, 1),
                entry(RenamedFrom, "old  name", 5, 6),
                entry(RenamedTo, "New", 5, 6),
            ],
            "REMOVED",
            "RENAMED FROM",
            "Old Name",
        ),
        (
            vec![
                entry(RenamedFrom, "A", 1, 2),
                entry(RenamedTo, "B", 1, 2),
                entry(RenamedFrom, "B", 3, 4),
                entry(RenamedTo, "C", 3, 4),
            ],
            "RENAMED TO",
            "RENAMED FROM",
            "B",
        ),
    ] {
        let notes = conflict_rules("f", &entries);
        assert_eq!(notes.len(), 1);
        assert_eq!(
            notes[0].message,
            format!(
                "`{first}` and `{second}` of this delta spec both name requirement `{key}`; one change cannot do both"
            )
        );
    }
    assert!(conflict_rules("f", &[entry(Added, "A", 1, 1), entry(Removed, "B", 2, 2)]).is_empty());
    assert_eq!(fold_name("Idle  Timeout"), "idle timeout");
    assert!(
        near_miss_rules(
            "f",
            &[
                entry(RenamedFrom, "Idle timeout", 1, 2),
                entry(RenamedTo, "Idle Timeout", 1, 2)
            ],
            &["Idle timeout".into()]
        )
        .is_empty()
    );
}

#[test]
fn add_and_rename_pins_use_the_original_target() {
    let source = "## ADDED Requirements\n### Requirement: Ghost\nIt MUST appear.\n#### Scenario: Seen\n- yes\n## RENAMED Requirements\nFROM: ### Requirement: Idle timeout\nTO: ### Requirement: New timeout\n";
    let pins = PINNED.replace("\"replace\"", "\"rename\"");
    let mut files = tree(&[
        ("changes/x/specs/session/spec.md", source),
        ("changes/x/vibe-change.toml", &pins),
    ]);
    let recipe = recipe("openspec", "2.2").unwrap();
    let result = recipe.lower(&files);
    assert!(result.diagnostics.is_empty());
    assert_eq!(
        result.changes[0]
            .operations
            .iter()
            .map(|op| op.base.as_deref())
            .collect::<Vec<_>>(),
        [Some("absent"), Some(DIGEST)]
    );
    files.files[1].bytes = vec![0xff];
    let invalid = recipe.lower(&files);
    assert!(
        invalid.changes[0]
            .operations
            .iter()
            .all(|op| op.base.is_none())
    );
    assert_eq!(invalid.diagnostics.len(), 1);
    assert_eq!(
        invalid.diagnostics[0].message,
        "this pins file is not valid UTF-8, so every operation of the change is unpinned"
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

const PINNED: &str = r###"schema = 1
recipe = "openspec/2.2#1"

[[pin]]
capability = "session"
class = "add"
key = "Ghost"
base = "absent"

[[pin]]
capability = "session"
class = "replace"
key = "Idle timeout"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
"###;

const NEAR: &str = r###"## MODIFIED Requirements
### Requirement: Idle Timeout
The system SHALL time out.
#### Scenario: S
- ok
## RENAMED Requirements
- FROM: ### Requirement: Idle  timeout
- TO: ### Requirement: idle timeout
"###;

const CONFLICT: &str = r###"## RENAMED Requirements
- FROM: ### Requirement: Idle timeout
- TO: ### Requirement: Session timeout

## MODIFIED Requirements
### Requirement: Session timeout
The system SHALL end a session after 5 minutes.
#### Scenario: S
- ok
"###;

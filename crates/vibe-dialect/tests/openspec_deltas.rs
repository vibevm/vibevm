//! Delta specs of the recipe openspec/2.2 (PROP-082 section 5).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-SECTIONS");

use vibe_core::manifest::change::OperationClass::{self, Add, Replace};
use vibe_dialect::openspec::{
    change::delta::{DeltaKind, delta_layout, frontmatter, operation_id},
    lex::lex,
};
use vibe_dialect::{LoweredOperation, Severity, SourceFile, SourceTree, recipe};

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

fn row(op: &LoweredOperation) -> (&str, OperationClass, &str, Option<&str>, u32, u32) {
    (
        op.id.as_str(),
        op.class,
        op.target.as_str(),
        op.parent.as_deref(),
        op.start_line,
        op.end_line,
    )
}

#[test]
fn added_and_modified_blocks_become_operations() {
    let small = "changes/shorten-idle-timeout/specs/session/spec.md";
    let big = "changes/big-change/specs/session/spec.md";
    let result = recipe("openspec", "2.2").unwrap().lower(&tree(&[
        ("specs/session/spec.md", SESSION.as_bytes()),
        (small, SHORTEN.as_bytes()),
        (big, BIG.as_bytes()),
    ]));
    let changes = &result.changes;
    assert_eq!(
        changes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["big-change", "shorten-idle-timeout"]
    );
    assert_eq!(changes[1].operations.len(), 1);
    let op = &changes[1].operations[0];
    assert_eq!(
        row(op),
        (
            "op-replace-617b4267f15a",
            Replace,
            "Idle_timeout",
            None,
            3,
            15
        )
    );
    assert_eq!((&*op.document, &*op.source), ("session", small));
    assert!(op.base.is_none() && op.to_key.is_none() && op.reason.is_none() && op.heir.is_none());
    let payload = op.payload.as_ref().unwrap();
    assert_eq!(payload.id.as_deref(), Some("Idle_timeout"));
    assert_eq!(payload.sections.len(), 2);
    let ops = &changes[0].operations;
    assert_eq!(
        ops.iter().map(row).collect::<Vec<_>>(),
        [
            (
                "op-add-a141df1ee0b8",
                Add,
                "Remember_me",
                Some("Requirements"),
                8,
                13
            ),
            (
                "op-replace-617b4267f15a",
                Replace,
                "Idle_timeout",
                None,
                23,
                24
            ),
            (
                "op-add-8045b70b5769",
                Add,
                "Second_section",
                Some("Requirements"),
                28,
                31
            )
        ]
    );
    assert_eq!(ops[0].payload.as_ref().unwrap().sections.len(), 1);
    let notes = &result.diagnostics;
    assert_eq!(
        notes
            .iter()
            .map(|d| {
                assert_eq!(d.file.as_deref(), Some(big));
                (d.severity, d.code, d.start_line, d.end_line)
            })
            .collect::<Vec<_>>(),
        [
            (Severity::Error, "ambiguous-key", Some(12), Some(13)),
            (Severity::Error, "duplicate-key", Some(15), Some(16)),
            (Severity::Error, "invalid-key", Some(18), Some(19)),
            (Severity::Warning, "no-modal-word", Some(23), Some(24)),
            (Severity::Error, "no-scenario", Some(23), Some(24))
        ]
    );
    assert_eq!(
        notes[1].message,
        "requirement `Remember me` is named twice in `ADDED Requirements`"
    );
    assert_eq!(
        notes[2].message,
        "requirement name `Purpose` is the id of a section of a capability spec, so this entry gives no operation"
    );
}

#[test]
fn layout_frontmatter_and_ids() {
    assert_eq!(
        operation_id(Replace, "session", "Idle timeout"),
        "op-replace-617b4267f15a"
    );
    assert_eq!(
        operation_id(Add, "notifications", "Daily digest"),
        "op-add-57f7875bfb0d"
    );
    let lexed = lex(BIG.as_bytes()).unwrap();
    assert_eq!(frontmatter(&lexed), Some(0..3));
    let layout = delta_layout(&lexed, "session");
    assert_eq!(
        (
            layout.title.as_str(),
            layout.title_line,
            layout.first_boundary
        ),
        ("Session delta", Some(3), 5)
    );
    assert_eq!(
        layout
            .sections
            .iter()
            .map(|s| (s.kind, s.title.as_str()))
            .collect::<Vec<_>>(),
        [
            (DeltaKind::Added, "ADDED Requirements"),
            (DeltaKind::Modified, "MODIFIED Requirements"),
            (DeltaKind::Added, "added requirements")
        ]
    );
    for key in ["\"quoted key\": 1", "'two words' :", "名２: text"] {
        assert_eq!(
            frontmatter(&lex(format!("---\n{key}\n---\n").as_bytes()).unwrap()),
            Some(0..3)
        );
    }
    for key in ["", "not a key", "key:value", "  key: value", "'': no"] {
        assert_eq!(
            frontmatter(&lex(format!("---\n{key}\n---\n").as_bytes()).unwrap()),
            None
        );
    }
}

#[test]
fn capability_order_and_file_refusals() {
    let result = recipe("openspec", "2.2").unwrap().lower(&tree(&[
        ("changes/x/specs/a/b/spec.md", SHORTEN.as_bytes()),
        ("changes/x/specs/a/spec.md", SHORTEN.as_bytes()),
        ("changes/x/specs/bad/spec.md", &[0xff]),
        ("changes/x/specs/PROP-1-b/spec.md", &[0xff]),
    ]));
    assert_eq!(
        result.changes[0]
            .operations
            .iter()
            .map(|op| op.document.as_str())
            .collect::<Vec<_>>(),
        ["a", "a/b"]
    );
    assert_eq!(
        result
            .diagnostics
            .iter()
            .map(|d| {
                assert_eq!(
                    (d.severity, d.code, d.start_line, d.end_line),
                    (Severity::Error, "unsupported-construct", None, None)
                );
                (d.file.as_deref(), d.message.as_str())
            })
            .collect::<Vec<_>>(),
        [
            (
                Some("changes/x/specs/PROP-1-b/spec.md"),
                "the capability path `PROP-1-b` cannot be a document path, so this file is not lowered"
            ),
            (
                Some("changes/x/specs/bad/spec.md"),
                "this file is not valid UTF-8, so it is not read"
            )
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

const BIG: &str = r###"---
title: Session changes
---
# Session delta

## ADDED Requirements

### Requirement: Remember me
The system SHALL remember a user for 30 days.
#### Scenario: Returning user
- works
#### Scenario: Returning user
- again

### Requirement: Remember me
The system SHALL do it twice.

### Requirement: Purpose
The system SHALL not be read.

## MODIFIED Requirements

### Requirement: Idle timeout
The session ends after 5 minutes.

## added requirements

### Requirement: Second section
The system MUST be appended.
#### Scenario: S
- ok
"###;

//! REMOVED and RENAMED entries of the recipe openspec/2.2 (PROP-082 section 5).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REMOVED");

use vibe_core::manifest::change::OperationClass::{Remove, Rename};
use vibe_dialect::openspec::change::delta::{
    RenameLine, captured_name, reason_of, removed_bullet_key, renamed_line,
};
use vibe_dialect::{Severity, SourceFile, SourceTree, recipe};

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
fn removals_and_renames_become_operations() {
    let source = "changes/retire/specs/session/spec.md";
    let result = recipe("openspec", "2.2").unwrap().lower(&tree(&[
        ("specs/session/spec.md", SESSION.as_bytes()),
        (source, RETIRE.as_bytes()),
        (
            "changes/retire/specs/auth/spec.md",
            b"## REMOVED Requirements\n- `### Requirement: Token`\n",
        ),
    ]));
    assert_eq!(result.changes.len(), 1);
    assert_eq!(result.changes[0].name, "retire");
    let ops: Vec<_> = result.changes[0]
        .operations
        .iter()
        .map(|op| {
            assert!(
                op.parent.is_none()
                    && op.heir.is_none()
                    && op.payload.is_none()
                    && op.base.is_none()
            );
            (
                op.id.as_str(),
                op.class,
                op.document.as_str(),
                op.target.as_str(),
                op.to_key.as_deref(),
                op.reason.as_deref(),
                op.start_line,
                op.end_line,
            )
        })
        .collect();
    assert_eq!(
        ops,
        [
            (
                "op-remove-38b32f1a2e69",
                Remove,
                "auth",
                "Token",
                None,
                None,
                2,
                2
            ),
            (
                "op-rename-617b4267f15a",
                Rename,
                "session",
                "Idle_timeout",
                Some("Session timeout"),
                None,
                3,
                4
            ),
            (
                "op-remove-1234aabb2b39",
                Remove,
                "session",
                "Legacy_grace",
                None,
                Some("Replaced by the idle timeout."),
                10,
                11
            ),
            (
                "op-remove-08ca750abcc8",
                Remove,
                "session",
                "Old_login",
                None,
                None,
                12,
                13
            )
        ]
    );
    let notes: Vec<_> = result
        .diagnostics
        .iter()
        .map(|d| {
            assert_eq!(d.file.as_deref(), Some(source));
            assert_eq!(d.severity, Severity::Error);
            (d.code, d.start_line, d.end_line, d.message.as_str())
        })
        .collect();
    let unpaired =
        "this RENAMED line has no partner; a `FROM:` line must be followed by a `TO:` line";
    assert_eq!(
        notes,
        [
            ("unsupported-construct", Some(5), Some(5), unpaired),
            ("unsupported-construct", Some(6), Some(6), unpaired),
            (
                "duplicate-key",
                Some(14),
                Some(14),
                "requirement `Legacy grace` is named twice in `REMOVED Requirements`"
            ),
            (
                "duplicate-key",
                Some(18),
                Some(19),
                "requirement `Idle timeout` is named twice in `RENAMED Requirements FROM`"
            )
        ]
    );
}

#[test]
fn entry_patterns() {
    assert_eq!(
        removed_bullet_key("- `### Requirement: Old login`"),
        Some("Old login".into())
    );
    assert_eq!(removed_bullet_key("* ###Requirement:X"), Some("X".into()));
    assert_eq!(removed_bullet_key("- ### requirement: X"), None);
    assert_eq!(removed_bullet_key("### Requirement: X"), None);
    assert_eq!(
        renamed_line("FROM: ### Requirement: Lonely start"),
        Some(RenameLine::From("Lonely start".into()))
    );
    assert_eq!(
        renamed_line("- TO: `### Requirement: Session timeout`"),
        Some(RenameLine::To("Session timeout".into()))
    );
    assert_eq!(renamed_line("- from: ### Requirement: X"), None);
    assert_eq!(reason_of("**Reason**:  a \t b ").as_deref(), Some("a b"));
    assert_eq!(reason_of("**Reason**:"), None);
    assert_eq!(captured_name(""), None);
    assert_eq!(captured_name(" `").as_deref(), Some("`"));
}

#[test]
fn only_successful_pairs_claim_names_and_fenced_entries_stay_text() {
    let text = "## RENAMED Requirements\nFROM: ### Requirement: A\nTO: ### Requirement: B\nFROM: ### Requirement: A\nTO: ### Requirement: B\nFROM: ### Requirement: C\nTO: ### Requirement: B\nFROM: ### Requirement: C\nTO: ### Requirement: D\n## REMOVED Requirements\n- ### Requirement: Gone\n```\n**Reason**: not this\n- ### Requirement: Not an entry\n```\n**Reason**: real\n";
    let result = recipe("openspec", "2.2")
        .unwrap()
        .lower(&tree(&[("changes/x/specs/c/spec.md", text.as_bytes())]));
    let ops = &result.changes[0].operations;
    assert_eq!(ops.len(), 3);
    assert_eq!(ops[1].target, "C");
    assert_eq!(ops[1].to_key.as_deref(), Some("D"));
    assert_eq!(ops[2].reason.as_deref(), Some("real"));
    assert_eq!(
        result
            .diagnostics
            .iter()
            .map(|d| (d.code, d.start_line))
            .collect::<Vec<_>>(),
        [
            ("duplicate-key", Some(4)),
            ("duplicate-key", Some(4)),
            ("duplicate-key", Some(6))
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

const RETIRE: &str = r###"## RENAMED Requirements

- FROM: `### Requirement: Idle timeout`
- TO: `### Requirement: Session timeout`
- TO: `### Requirement: Orphan`
FROM: ### Requirement: Lonely start

## REMOVED Requirements

### Requirement: Legacy grace
**Reason**: Replaced by   the idle   timeout.
- `### Requirement: Old login`
Some explanation.
- ### Requirement: Legacy grace

## RENAMED Requirements

* FROM: ### Requirement: Idle timeout
* TO: ### Requirement: Other name
"###;

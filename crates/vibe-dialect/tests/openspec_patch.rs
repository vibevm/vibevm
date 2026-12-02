//! The patch backend of the edition openspec/2.2 on existing capability specs (PROP-082 section 10).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS");

use vibe_core::manifest::change::OperationClass;
use vibe_dialect::{
    Diagnostic, PlannedOperation, SourceFile, SourceTree, TextEdit, apply_edits, patch_backend,
    recipe,
};

/// The opening example of PROP-082 (21 lines).
const SESSION: &str = concat!(
    "# Session\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sessions keep a user signed in between requests and end when the user is away.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 15 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 15 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 15 minutes\n",
    "- **THEN** the session is closed\n",
);

/// The delta spec of the opening example of PROP-082 (15 lines).
const SHORTEN: &str = concat!(
    "## MODIFIED Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 10 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 10 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 10 minutes\n",
    "- **THEN** the session is closed\n",
);

/// A capability spec with layout to normalise (33 lines; line 6 ends in three spaces).
const AUTH: &str = concat!(
    "# Auth\n",
    "\n",
    "## Purpose\n",
    "\n",
    "\n",
    "Sign-in rules for the product.   \n",
    "\n",
    "## Requirements\n",
    "\n",
    "Shared preface.\n",
    "\n",
    "### Requirement: Login\n",
    "The system SHALL log a user in.\n",
    "#### Scenario: Works\n",
    "- ok\n",
    "\n",
    "\n",
    "### Requirement: Lockout\n",
    "The system SHALL lock an account after 5 failures.\n",
    "#### Scenario: Locked\n",
    "```text\n",
    "\n",
    "\n",
    "kept as is\n",
    "```\n",
    "\n",
    "### Requirement: Legacy grace\n",
    "The system SHALL keep a grace period of 5 minutes.\n",
    "#### Scenario: Grace\n",
    "- ok\n",
    "\n",
    "## Notes\n",
    "Free text.\n",
);

/// The delta spec of the change `rework-auth` (23 lines).
const REWORK: &str = concat!(
    "## ADDED Requirements\n",
    "\n",
    "### Requirement: Remember me\n",
    "The system SHALL remember a user for 30 days.\n",
    "#### Scenario: Returning user\n",
    "- remembered\n",
    "\n",
    "## MODIFIED Requirements\n",
    "\n",
    "### Requirement: Login\n",
    "The system SHALL log a user in with a password.\n",
    "#### Scenario: Works\n",
    "- ok\n",
    "\n",
    "## REMOVED Requirements\n",
    "\n",
    "### Requirement: Legacy grace\n",
    "**Reason**: Not needed.\n",
    "\n",
    "## RENAMED Requirements\n",
    "\n",
    "- FROM: `### Requirement: Lockout`\n",
    "- TO: `### Requirement: Account lockout`\n",
);

/// `AUTH` after the four operations of `rework-auth` (31 lines).
const EXPECTED: &str = concat!(
    "# Auth\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sign-in rules for the product.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "Shared preface.\n",
    "\n",
    "### Requirement: Login\n",
    "The system SHALL log a user in with a password.\n",
    "#### Scenario: Works\n",
    "- ok\n",
    "\n",
    "### Requirement: Account lockout\n",
    "The system SHALL lock an account after 5 failures.\n",
    "#### Scenario: Locked\n",
    "```text\n",
    "\n",
    "\n",
    "kept as is\n",
    "```\n",
    "\n",
    "### Requirement: Remember me\n",
    "The system SHALL remember a user for 30 days.\n",
    "#### Scenario: Returning user\n",
    "- remembered\n",
    "\n",
    "## Notes\n",
    "Free text.\n",
);

const REWORK_PATH: &str = "changes/rework-auth/specs/auth/spec.md";

fn tree(files: &[(&str, &str)]) -> SourceTree {
    SourceTree {
        files: files
            .iter()
            .map(|(path, text)| SourceFile {
                path: path.to_string(),
                bytes: text.as_bytes().to_vec(),
            })
            .collect(),
    }
}

fn op(
    id: &str,
    class: OperationClass,
    document: &str,
    target: &str,
    source: &str,
    lines: (u32, u32),
) -> PlannedOperation {
    PlannedOperation {
        id: id.to_string(),
        class,
        document: document.to_string(),
        target: target.to_string(),
        parent: None,
        to_key: None,
        reason: None,
        heir: None,
        payload: None,
        source: source.to_string(),
        start_line: lines.0,
        end_line: lines.1,
    }
}

fn plan(
    files: &[(&str, &str)],
    operations: &[PlannedOperation],
) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
    patch_backend("openspec", "2.2")
        .unwrap()
        .plan(&tree(files), operations)
}

/// The operations of `rework-auth` in fold order: rename, remove, replace, add.
fn rework() -> Vec<PlannedOperation> {
    let mut rename = op(
        "op-rename-lockout",
        OperationClass::Rename,
        "auth",
        "Lockout",
        REWORK_PATH,
        (22, 23),
    );
    rename.to_key = Some("Account lockout".to_string());
    let mut remove = op(
        "op-remove-legacy-grace",
        OperationClass::Remove,
        "auth",
        "Legacy_grace",
        REWORK_PATH,
        (17, 18),
    );
    remove.reason = Some("Not needed.".to_string());
    let replace = op(
        "op-replace-login",
        OperationClass::Replace,
        "auth",
        "Login",
        REWORK_PATH,
        (10, 13),
    );
    let mut add = op(
        "op-add-remember-me",
        OperationClass::Add,
        "auth",
        "Remember_me",
        REWORK_PATH,
        (3, 6),
    );
    add.parent = Some("Requirements".to_string());
    vec![rename, remove, replace, add]
}

#[test]
fn four_classes_rewrite_one_capability_spec() {
    let files = [("specs/auth/spec.md", AUTH), (REWORK_PATH, REWORK)];
    let edits = plan(&files, &rework()).unwrap();
    assert_eq!(
        edits,
        [TextEdit {
            path: "specs/auth/spec.md".to_string(),
            start: 0,
            end: AUTH.len(),
            replacement: EXPECTED.as_bytes().to_vec(),
        }]
    );
    let edited = apply_edits(&tree(&files), &edits).unwrap();
    let lowered = recipe("openspec", "2.2").unwrap().lower(&edited);
    let auth = lowered
        .documents
        .iter()
        .find(|document| document.path == "auth")
        .unwrap();
    let ids: Vec<&str> = auth.units.iter().map(|unit| unit.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "Purpose",
            "Requirements",
            "Login",
            "Login-s-Works",
            "Account_lockout",
            "Account_lockout-s-Locked",
            "Remember_me",
            "Remember_me-s-Returning_user",
        ]
    );
}

#[test]
fn line_endings_follow_the_file_and_no_byte_order_mark_is_written() {
    let crlf = format!("\u{feff}{}", AUTH.replace('\n', "\r\n"));
    let edits = plan(
        &[("specs/auth/spec.md", crlf.as_str()), (REWORK_PATH, REWORK)],
        &rework(),
    )
    .unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].end, crlf.len());
    assert_eq!(
        edits[0].replacement,
        EXPECTED.replace('\n', "\r\n").into_bytes()
    );
}

#[test]
fn one_operation_rewrites_only_its_block() {
    let shorten = "changes/shorten-idle-timeout/specs/session/spec.md";
    let replace = op(
        "op-replace-617b4267f15a",
        OperationClass::Replace,
        "session",
        "Idle_timeout",
        shorten,
        (3, 15),
    );
    let edits = plan(
        &[("specs/session/spec.md", SESSION), (shorten, SHORTEN)],
        &[replace],
    )
    .unwrap();
    assert_eq!(
        edits[0].replacement,
        SESSION.replace("15 minutes", "10 minutes").into_bytes()
    );
    let mut rename = op(
        "op-rename-617b4267f15a",
        OperationClass::Rename,
        "session",
        "Idle_timeout",
        "changes/rename-idle-timeout/specs/session/spec.md",
        (3, 4),
    );
    rename.to_key = Some("Session timeout".to_string());
    let edits = plan(&[("specs/session/spec.md", SESSION)], &[rename]).unwrap();
    assert_eq!(
        edits[0].replacement,
        SESSION
            .replace(
                "### Requirement: Idle timeout",
                "### Requirement: Session timeout"
            )
            .into_bytes()
    );
}

#[test]
fn operations_the_edition_cannot_write_are_refused() {
    let source = "changes/x/specs/session/spec.md";
    let files = [
        ("specs/session/spec.md", SESSION),
        (
            "specs/plain/spec.md",
            "# Plain\n\n## Purpose\n\nNo requirements section here.\n",
        ),
    ];
    let found = plan(
        &files,
        &[
            op(
                "op-retext-1",
                OperationClass::Retext,
                "session",
                "Idle_timeout",
                source,
                (1, 1),
            ),
            op(
                "op-move-1",
                OperationClass::Move,
                "session",
                "Idle_timeout",
                source,
                (1, 1),
            ),
            op(
                "op-replace-1",
                OperationClass::Replace,
                "session",
                "Missing",
                source,
                (1, 1),
            ),
            op(
                "op-add-1",
                OperationClass::Add,
                "session",
                "New",
                source,
                (5, 9),
            ),
            op(
                "op-remove-1",
                OperationClass::Remove,
                "plain",
                "Anything",
                source,
                (1, 1),
            ),
        ],
    )
    .unwrap_err();
    let summary: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|d| {
            (
                d.code,
                d.file.as_deref().unwrap_or_default(),
                d.message.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "target-missing",
                "changes/x/specs/session/spec.md",
                "operation `op-add-1` copies the lines 5-9 of `changes/x/specs/session/spec.md`, which do not exist"
            ),
            (
                "target-missing",
                "specs/plain/spec.md",
                "operation `op-remove-1` finds no Requirements section in `specs/plain/spec.md`"
            ),
            (
                "target-missing",
                "specs/session/spec.md",
                "operation `op-replace-1` finds no requirement with the id `Missing` in `specs/session/spec.md`"
            ),
            (
                "unsupported-target-format",
                "specs/session/spec.md",
                "operation `op-move-1` of class `move` has no text in the edition openspec/2.2"
            ),
            (
                "unsupported-target-format",
                "specs/session/spec.md",
                "operation `op-retext-1` of class `retext` has no text in the edition openspec/2.2"
            ),
        ]
    );
    assert!(
        found
            .iter()
            .all(|d| d.severity == vibe_dialect::Severity::Error && d.start_line.is_none())
    );
}

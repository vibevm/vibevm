//! A capability spec that a change creates (PROP-082 #PATCH-NEW-CAPABILITY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NEW-CAPABILITY");

use vibe_core::manifest::change::OperationClass;
use vibe_dialect::openspec::patch::new_capability_text;
use vibe_dialect::{
    Diagnostic, PlannedOperation, SourceFile, SourceTree, TextEdit, apply_edits, patch_backend,
    recipe,
};

const NOTIFY_PATH: &str = "changes/add-notifications/specs/notifications/spec.md";

/// The delta spec of the change `add-notifications` (10 lines).
const NOTIFY: &str = concat!(
    "## Purpose\n",
    "\n",
    "Notifications tell a user about activity on the account, once a day at most.\n",
    "\n",
    "## ADDED Requirements\n",
    "\n",
    "### Requirement: Daily digest\n",
    "The system SHALL send one digest per day.\n",
    "#### Scenario: Activity happened\n",
    "- a digest is sent\n",
);

/// The capability spec the fold creates (12 lines).
const CREATED: &str = concat!(
    "# notifications Specification\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Notifications tell a user about activity on the account, once a day at most.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Daily digest\n",
    "The system SHALL send one digest per day.\n",
    "#### Scenario: Activity happened\n",
    "- a digest is sent\n",
);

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

fn add(
    id: &str,
    document: &str,
    target: &str,
    source: &str,
    lines: (u32, u32),
) -> PlannedOperation {
    PlannedOperation {
        id: id.to_string(),
        class: OperationClass::Add,
        document: document.to_string(),
        target: target.to_string(),
        parent: Some("Requirements".to_string()),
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

#[test]
fn an_added_requirement_creates_its_capability_spec() {
    let files = [(NOTIFY_PATH, NOTIFY)];
    let edits = plan(
        &files,
        &[add(
            "op-add-57f7875bfb0d",
            "notifications",
            "Daily_digest",
            NOTIFY_PATH,
            (7, 10),
        )],
    )
    .unwrap();
    assert_eq!(
        edits,
        [TextEdit {
            path: "specs/notifications/spec.md".to_string(),
            start: 0,
            end: 0,
            replacement: CREATED.as_bytes().to_vec(),
        }]
    );
    assert_eq!(
        new_capability_text(&tree(&files), "add-notifications", "notifications"),
        "# notifications Specification\n\n## Purpose\n\nNotifications tell a user about activity on the account, once a day at most.\n\n## Requirements\n"
    );
    let edited = apply_edits(&tree(&files), &edits).unwrap();
    let lowered = recipe("openspec", "2.2").unwrap().lower(&edited);
    let created = lowered
        .documents
        .iter()
        .find(|document| document.path == "notifications")
        .unwrap();
    let ids: Vec<&str> = created.units.iter().map(|unit| unit.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "Purpose",
            "Requirements",
            "Daily_digest",
            "Daily_digest-s-Activity_happened"
        ]
    );
}

#[test]
fn an_unusable_or_missing_purpose_gives_the_placeholder() {
    let placeholder =
        "TBD - created by archiving change add-notifications. Update Purpose after archive.";
    let commented = NOTIFY.replace(
        "Notifications tell a user about activity on the account, once a day at most.",
        "<!-- describe it -->",
    );
    let heading = NOTIFY.replace(
        "Notifications tell a user",
        "### Notes\nNotifications tell a user",
    );
    let without = NOTIFY.replace(
        "## Purpose\n\nNotifications tell a user about activity on the account, once a day at most.\n\n",
        "",
    );
    for text in [commented.as_str(), heading.as_str(), without.as_str()] {
        assert_eq!(
            new_capability_text(
                &tree(&[(NOTIFY_PATH, text)]),
                "add-notifications",
                "notifications"
            ),
            format!(
                "# notifications Specification\n\n## Purpose\n\n{placeholder}\n\n## Requirements\n"
            )
        );
    }
    let nested = "changes/add-alerts/specs/platform/alerts/spec.md";
    let edits = plan(
        &[(nested, "## ADDED Requirements\n\n### Requirement: Alert\nThe system SHALL alert.\n#### Scenario: S\n- ok\n")],
        &[add("op-add-1", "platform/alerts", "Alert", nested, (3, 6))],
    )
    .unwrap();
    assert_eq!(edits[0].path, "specs/platform/alerts/spec.md");
    assert_eq!(
        String::from_utf8(edits[0].replacement.clone()).unwrap(),
        "# platform/alerts Specification\n\n## Purpose\n\nTBD - created by archiving change add-alerts. Update Purpose after archive.\n\n## Requirements\n\n### Requirement: Alert\nThe system SHALL alert.\n#### Scenario: S\n- ok\n"
    );
}

#[test]
fn only_an_add_creates_a_capability_spec() {
    let mut replace = add(
        "op-replace-1",
        "billing",
        "Invoice",
        "changes/tune/specs/billing/spec.md",
        (1, 1),
    );
    replace.class = OperationClass::Replace;
    replace.parent = None;
    let found = plan(&[], &[replace]).unwrap_err();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].code, found[0].message.as_str()),
        (
            "target-missing",
            "operation `op-replace-1` finds no Requirements section in `specs/billing/spec.md`"
        )
    );
}

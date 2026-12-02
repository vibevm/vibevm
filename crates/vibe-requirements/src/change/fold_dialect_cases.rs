//! Plan an open dialect change against its current and prospective archived documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS");
use super::*;
use std::{fs, path::Path};
use vibe_dialect::Severity;
use vibe_specdoc::doc::Section;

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
const MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.acme\"\n",
    "name = \"auth\"\n",
    "version = \"1.0.0\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \"openspec\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"openspec\"\n",
    "edition = \"2.2\"\n",
    "mount = \"openspec\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \".\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"speckit\"\n",
    "edition = \"1.4\"\n",
    "mount = \"speckit\"\n",
);
const RENAME: &str = "## RENAMED Requirements\n\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n";
const LEGACY: &str = "## REMOVED Requirements\n\n### Requirement: Old grace\n**Reason**: Gone.\n";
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
const TODAY: &str = "2026-11-30";

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn read(files: &[(&str, &str)]) -> DialectChanges {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    write(root.path(), "openspec/specs/session/spec.md", SESSION);
    for (path, text) in files {
        write(root.path(), path, text);
    }
    read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap())
        .unwrap()
}

fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|section| {
        if section.id.as_deref() == Some(id) {
            Some(section)
        } else {
            find(&section.sections, id)
        }
    })
}

fn plan(read: &DialectChanges, id: &str, allow_unpinned: bool) -> Option<DialectFold> {
    let Ok(Named::Dialect(change)) = resolve(read, id) else {
        panic!("{id} names no dialect change");
    };
    plan_dialect_fold(read, change, allow_unpinned, TODAY)
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD"
)]
fn a_change_that_cannot_be_folded_stops() {
    let read = read(&[
        (
            "openspec/changes/broken/specs/spec.md",
            "## ADDED Requirements\n",
        ),
        (
            "specs/007-remember-me/spec.md",
            "# Feature Specification: Remember me\n",
        ),
    ]);
    let broken = plan(&read, "openspec:broken", false).unwrap();
    assert!(broken.stopped);
    let report = broken.evaluation.plan;
    assert!(report.operations.is_empty());
    assert_eq!(report.change, "broken");
    assert_eq!(report.freshness, Freshness::Unknown);
    assert_eq!(report.diagnostics.len(), 1);
    let d = &report.diagnostics[0];
    assert_eq!(
        (d.severity, d.code, d.file.as_deref()),
        (
            Severity::Error,
            "unsupported-construct",
            Some("openspec/changes/broken/specs/spec.md")
        )
    );
    let unsupported = plan(&read, "speckit:007-remember-me", false).unwrap();
    assert!(unsupported.stopped);
    assert!(unsupported.evaluation.plan.operations.is_empty());
    let reasons = &unsupported.evaluation.plan.diagnostics;
    assert_eq!(reasons.len(), 1);
    assert_eq!(
        (reasons[0].code, reasons[0].file.as_deref()),
        ("unsupported-target-format", Some("specs/007-remember-me"))
    );
    assert_eq!(
        reasons[0].message,
        "the dialect edition `speckit/1.4` has no patch backend, so its changes are not folded"
    );
    assert!(matches!(
        resolve(&read, "openspec:missing"),
        Err(ModelError::NoChange { .. })
    ));
    let Ok(Named::Dialect(change)) = resolve(&read, "openspec:broken") else {
        panic!("openspec:broken names no dialect change")
    };
    assert!(plan_dialect_fold(&DialectChanges::default(), change, false, TODAY).is_none());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CURRENT-DOCUMENTS")]
fn a_new_capability_is_planned_on_its_skeleton() {
    let read = read(&[(
        "openspec/changes/add-notifications/specs/notifications/spec.md",
        NOTIFY,
    )]);
    let fold = plan(&read, "openspec:add-notifications", true).unwrap();
    assert!(!fold.stopped);
    assert_eq!(fold.archive, "2026-11-30-add-notifications");
    let rows = &fold.evaluation.plan.operations;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].id.as_str(), rows[0].outcome, rows[0].code),
        ("op-add-57f7875bfb0d", OperationOutcome::Apply, None)
    );
    assert!(
        find(
            &fold.evaluation.documents["openspec/notifications"].sections,
            "Daily_digest"
        )
        .is_some()
    );
    assert!(read.documents.get("openspec/notifications").is_none());
    assert_eq!(
        archive_name("2026-01-02-shorten", TODAY),
        "2026-01-02-shorten"
    );
    assert_eq!(archive_name("2026-1-02-x", TODAY), "2026-11-30-2026-1-02-x");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS")]
fn planned_tombstones_are_those_of_the_archive() {
    let read = read(&[
        (
            "openspec/changes/archive/2026-01-01-legacy/specs/session/spec.md",
            LEGACY,
        ),
        (
            "openspec/changes/rename-idle-timeout/specs/session/spec.md",
            RENAME,
        ),
    ]);
    let fold = plan(&read, "openspec:rename-idle-timeout", true).unwrap();
    let sections = &fold.evaluation.documents["openspec/session"].sections;
    let req = find(sections, "Requirements").unwrap();
    assert_eq!(
        req.sections
            .iter()
            .map(|s| s.id.as_deref())
            .collect::<Vec<_>>(),
        [
            Some("Session_timeout"),
            Some("Idle_timeout"),
            Some("Old_grace")
        ]
    );
    let old = find(sections, "Idle_timeout").unwrap();
    assert_eq!(
        old.status.as_ref().unwrap().r#ref.as_deref(),
        Some("#Session_timeout")
    );
    let mut tree = read.sources[0].tree.clone();
    for file in &mut tree.files {
        if file.path == "specs/session/spec.md" {
            file.bytes = SESSION
                .replace(
                    "### Requirement: Idle timeout",
                    "### Requirement: Session timeout",
                )
                .into_bytes();
        }
        file.path = file.path.replace(
            "changes/rename-idle-timeout/",
            "changes/archive/2026-11-30-rename-idle-timeout/",
        );
    }
    tree.files.sort_by(|a, b| a.path.cmp(&b.path));
    let lowered = vibe_dialect::recipe("openspec", "2.2")
        .unwrap()
        .lower(&tree);
    let session = lowered
        .documents
        .iter()
        .find(|doc| doc.path == "session")
        .unwrap();
    let expected = vibe_specdoc::unit_digest(find(&session.doc.sections, "Idle_timeout").unwrap());
    assert_eq!(
        fold.evaluation
            .touched
            .iter()
            .find(|u| u.id == "Idle_timeout")
            .unwrap()
            .digest,
        expected
    );
    assert_eq!(
        fold.evaluation
            .plan
            .operations
            .iter()
            .find(|r| r.id == "op-rename-617b4267f15a")
            .unwrap()
            .planned,
        Some(expected)
    );
}

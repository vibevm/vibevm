//! Close an OpenSpec change only when every operation is already applied.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC");
use super::*;
use std::{fs, path::Path};
use vibe_core::manifest::change::{ClosureRecord, DialectPayload, dialect_delta_identity};
use vibe_dialect::Severity;
use vibe_specdoc::doc::Section;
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
);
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
const TIDY_REMOVE: &str = "\n## REMOVED Requirements\n\n### Requirement: Legacy grace\n**Reason**: Replaced by the idle timeout.\n";
const LEGACY: &str = "## REMOVED Requirements\n\n### Requirement: Old grace\n**Reason**: Gone.\n";
const TODAY: &str = "2026-11-30";
const DOC: &str = "spec://org.acme/auth/openspec/session";

fn put(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "vibe.toml", MANIFEST);
    for (path, text) in files {
        put(root.path(), path, text);
    }
    root
}

fn read(root: &tempfile::TempDir) -> DialectChanges {
    read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap())
        .unwrap()
}

fn close(root: &tempfile::TempDir, id: &str) -> CloseReport {
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let read = read_dialect_changes(&selected).unwrap();
    let Ok(Named::Dialect(change)) = resolve(&read, id) else {
        panic!("{id} names no dialect change");
    };
    close_dialect_change(&selected, &read, change, TODAY).unwrap()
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

const CAP: &str = "openspec/specs/session/spec.md";
const DELTA: &str = "openspec/changes/shorten/specs/session/spec.md";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
fn a_change_merged_by_hand_is_closed_and_archived() {
    let merged = SESSION.replace("15 minutes", "10 minutes");
    let tidy = format!("{SHORTEN}{TIDY_REMOVE}");
    let root = project(&[
        (CAP, &merged),
        ("openspec/changes/tidy-session/specs/session/spec.md", &tidy),
    ]);
    let change = read(&root)
        .changes
        .into_iter()
        .find(|c| c.id == "tidy-session")
        .unwrap();
    let report = close(&root, "openspec:tidy-session");
    let archive = "openspec/changes/archive/2026-11-30-tidy-session";
    let path = format!("{archive}/closure.toml");
    assert_eq!(report.outcome, CloseOutcome::Closed);
    assert_eq!(report.path.as_ref(), Some(&path));
    assert!(report.diagnostics.is_empty());
    assert_eq!(fs::read_to_string(root.path().join(CAP)).unwrap(), merged);
    assert!(!root.path().join("openspec/changes/tidy-session").exists());
    assert_eq!(
        fs::read_to_string(root.path().join(archive).join("specs/session/spec.md")).unwrap(),
        tidy
    );
    let closure =
        ClosureRecord::parse_str(&fs::read_to_string(root.path().join(path)).unwrap()).unwrap();
    let observed = read(&root);
    let doc = &observed.documents.get("openspec/session").unwrap().doc;
    assert_eq!(closure.change, "tidy-session");
    assert_eq!(closure.operations.len(), 2);
    for id in ["Idle_timeout", "Legacy_grace"] {
        let address = format!("{DOC}#{id}");
        let op = closure
            .operations
            .iter()
            .find(|op| op.target == address)
            .unwrap();
        let section = find(&doc.sections, id).unwrap();
        assert_eq!(op.result, Some(vibe_specdoc::unit_digest(section)));
        if id == "Legacy_grace" {
            assert_eq!(
                section.status.as_ref().unwrap().comment.as_deref(),
                Some("Replaced by the idle timeout.")
            );
        }
    }
    let block = SHORTEN.lines().skip(2).collect::<Vec<_>>().join("\n");
    let items = change
        .operations
        .iter()
        .map(|op| DialectPayload {
            operation: op,
            payload: if op.class == OperationClass::Replace {
                block.as_bytes()
            } else {
                b""
            },
        })
        .collect::<Vec<_>>();
    assert_eq!(
        closure.delta_identity,
        dialect_delta_identity("tidy-session", "org.acme/auth", ".", &items)
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
fn a_change_that_is_not_applied_is_refused() {
    let root = project(&[(CAP, SESSION), (DELTA, SHORTEN)]);
    let report = close(&root, "openspec:shorten");
    assert_eq!(report.outcome, CloseOutcome::Refused);
    assert_eq!(report.path, None);
    assert_eq!(report.diagnostics.len(), 1);
    let d = &report.diagnostics[0];
    assert_eq!((d.severity, d.code), (Severity::Error, "not-applied"));
    assert_eq!(d.address, Some(format!("{DOC}#Idle_timeout")));
    assert_eq!(d.file.as_deref(), Some(CAP));
    assert_eq!(d.fix.as_deref(), Some("run vibe change apply first"));
    assert!(root.path().join("openspec/changes/shorten").is_dir());
    assert!(
        !root
            .path()
            .join("openspec/changes/shorten/closure.toml")
            .exists()
    );
    assert!(!root.path().join("openspec/changes/archive").exists());
    let merged = SESSION.replace("15 minutes", "10 minutes");
    let root = project(&[(CAP, &merged), (DELTA, SHORTEN)]);
    fs::create_dir_all(
        root.path()
            .join("openspec/changes/archive/2026-11-30-shorten"),
    )
    .unwrap();
    let collision = close(&root, "openspec:shorten");
    assert_eq!(collision.outcome, CloseOutcome::Refused);
    assert_eq!(collision.path, None);
    assert_eq!(collision.diagnostics.last().unwrap().code, "target-exists");
    assert!(root.path().join("openspec/changes/shorten").is_dir());
    let root = project(&[
        (CAP, SESSION),
        (
            "openspec/changes/broken/specs/spec.md",
            "## ADDED Requirements\n",
        ),
    ]);
    let broken = close(&root, "openspec:broken");
    assert_eq!(broken.outcome, CloseOutcome::Refused);
    assert_eq!(
        (broken.diagnostics[0].severity, broken.diagnostics[0].code),
        (Severity::Error, "unsupported-construct")
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
fn an_archive_without_a_closure_is_closed_space() {
    let root = project(&[
        (CAP, SESSION),
        (
            "openspec/changes/archive/2026-01-01-legacy/specs/session/spec.md",
            LEGACY,
        ),
    ]);
    let observed = read(&root);
    assert!(
        observed.sources[0]
            .lowered
            .changes
            .iter()
            .any(|c| c.name == "2026-01-01-legacy" && c.space == vibe_dialect::Space::Closed)
    );
    assert!(observed.changes.is_empty());
}

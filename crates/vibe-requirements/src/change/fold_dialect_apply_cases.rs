//! Dialect apply publishes and verifies specs, a closure, and the archived change.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC");
use super::*;
use std::fs;
use vibe_core::manifest::change::{ClosureRecord, DialectPayload, dialect_delta_identity};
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
/// The capability spec that `NOTIFY` creates (PROP-082 PATCH-NEW-CAPABILITY).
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
const TODAY: &str = "2026-11-30";
const DOC: &str = "spec://org.acme/auth/openspec/session";

fn put(root: &tempfile::TempDir, path: &str, text: &str) {
    let file = root.path().join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    put(&root, "vibe.toml", MANIFEST);
    put(&root, "openspec/specs/session/spec.md", SESSION);
    for (path, text) in files {
        put(&root, path, text);
    }
    root
}

fn text(root: &tempfile::TempDir, path: &str) -> String {
    fs::read_to_string(root.path().join(path)).unwrap()
}

/// Plan and apply the change that `id` names; `tamper` runs on the plan first.
fn fold(root: &tempfile::TempDir, id: &str, tamper: impl FnOnce(&mut DialectFold)) -> FoldResult {
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let read = read_dialect_changes(&selected).unwrap();
    let Ok(Named::Dialect(change)) = resolve(&read, id) else {
        panic!("{id} names no dialect change");
    };
    let mut planned = plan_dialect_fold(&read, change, true, TODAY).unwrap();
    tamper(&mut planned);
    apply_dialect_fold(&selected, &read, change, planned).unwrap()
}

fn zero(fold: &mut DialectFold) {
    for unit in &mut fold.evaluation.touched {
        unit.digest = format!("sha256:{}", "0".repeat(64));
    }
}

const CAP: &str = "openspec/specs/session/spec.md";
const DELTA: &str = "openspec/changes/shorten/specs/session/spec.md";
const ARCHIVE: &str = "openspec/changes/archive/2026-11-30-shorten";
const CLOSURE: &str = "openspec/changes/archive/2026-11-30-shorten/closure.toml";

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC"
)]
fn a_fold_writes_specs_closure_and_archive() {
    let root = project(&[(DELTA, SHORTEN)]);
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let read = read_dialect_changes(&selected).unwrap();
    let change = read.changes.iter().find(|c| c.id == "shorten").unwrap();
    let result = fold(&root, "openspec:shorten", |_| {});
    assert_eq!(result.outcome, FoldOutcome::Applied);
    assert_eq!(result.files, [CLOSURE, CAP]);
    assert_eq!(result.operations[0].outcome, OperationOutcome::Applied);
    let updated = SESSION.replace("15 minutes", "10 minutes");
    assert_eq!(text(&root, CAP), updated);
    assert!(!root.path().join("openspec/changes/shorten").exists());
    assert_eq!(
        text(&root, &format!("{ARCHIVE}/specs/session/spec.md")),
        SHORTEN
    );
    let after = read_dialect_changes(&selected).unwrap();
    let idle = vibe_specdoc::unit_digest(
        after
            .documents
            .live_unit(&format!("{DOC}#Idle_timeout"))
            .unwrap(),
    );
    let closure = ClosureRecord::parse_str(&text(&root, CLOSURE)).unwrap();
    assert_eq!(closure.change, "shorten");
    assert_eq!(closure.operations[0].base, None);
    assert_eq!(closure.operations[0].result.as_ref(), Some(&idle));
    assert_eq!(result.operations[0].result, Some(idle));
    let payload = SHORTEN.lines().skip(2).collect::<Vec<_>>().join("\n");
    assert_eq!(
        closure.delta_identity,
        dialect_delta_identity(
            "shorten",
            "org.acme/auth",
            ".",
            &[DialectPayload {
                operation: &change.operations[0],
                payload: payload.as_bytes()
            }]
        )
    );
    put(
        &root,
        "openspec/changes/again/specs/session/spec.md",
        SHORTEN,
    );
    let again = fold(&root, "openspec:again", |_| {});
    assert_eq!(again.outcome, FoldOutcome::Applied);
    assert_eq!(
        again.operations[0].outcome,
        OperationOutcome::AlreadyApplied
    );
    assert_eq!(
        again.files,
        ["openspec/changes/archive/2026-11-30-again/closure.toml"]
    );
    assert_eq!(text(&root, CAP), updated);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]
fn an_existing_archive_or_a_changed_file_refuses_the_fold() {
    let root = project(&[(DELTA, SHORTEN)]);
    fs::create_dir_all(root.path().join(ARCHIVE)).unwrap();
    let result = fold(&root, "openspec:shorten", |_| {});
    assert_eq!(result.outcome, FoldOutcome::Refused);
    let d = result.diagnostics.last().unwrap();
    assert_eq!(
        (d.code, d.file.as_deref()),
        ("target-exists", Some(ARCHIVE))
    );
    assert_eq!(
        d.message,
        format!(
            "the archive directory `{ARCHIVE}` exists already, so the change cannot be archived"
        )
    );
    assert_eq!(text(&root, CAP), SESSION);
    assert_eq!(text(&root, DELTA), SHORTEN);
    let root = project(&[(DELTA, SHORTEN)]);
    let edited = format!("{SESSION}\nEdited after the plan.\n");
    let result = fold(&root, "openspec:shorten", |_| put(&root, CAP, &edited));
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert_eq!(result.operations[0].code, Some("stale-base"));
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.message == "the file changed after the fold read it")
    );
    assert_eq!(text(&root, CAP), edited);
    assert!(
        !root
            .path()
            .join("openspec/changes/shorten/closure.toml")
            .exists()
    );
}

#[cfg(unix)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]
fn an_archive_behind_a_link_is_never_entered() {
    let root = project(&[(DELTA, SHORTEN)]);
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("openspec/changes/archive"))
        .unwrap();
    let result = fold(&root, "openspec:shorten", |_| {});
    assert_eq!(result.outcome, FoldOutcome::Restored);
    assert!(result.files.is_empty());
    assert_eq!(text(&root, CAP), SESSION);
    assert_eq!(text(&root, DELTA), SHORTEN);
    assert!(
        !root
            .path()
            .join("openspec/changes/shorten/closure.toml")
            .exists()
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]
fn a_new_capability_and_a_failed_check_after_writing() {
    let new = "openspec/specs/notifications/spec.md";
    let root = project(&[
        (DELTA, SHORTEN),
        (
            "openspec/changes/add-notifications/specs/notifications/spec.md",
            NOTIFY,
        ),
    ]);
    for id in ["shorten", "add-notifications"] {
        let result = fold(&root, &format!("openspec:{id}"), zero);
        assert_eq!(result.outcome, FoldOutcome::Restored);
        assert!(result.files.is_empty());
        assert_eq!(result.operations[0].outcome, OperationOutcome::Apply);
        let d = result
            .diagnostics
            .iter()
            .find(|d| d.code == "post-verify-mismatch")
            .unwrap();
        assert_eq!(
            d.fix.as_deref(),
            Some("report this as a defect; the files were restored")
        );
        if id == "shorten" {
            assert_eq!(d.address, Some(format!("{DOC}#Idle_timeout")));
        }
        assert_eq!(text(&root, CAP), SESSION);
        assert!(!root.path().join(new).exists());
        let open = root.path().join(format!("openspec/changes/{id}"));
        assert!(open.is_dir());
        assert!(!open.join("closure.toml").exists());
        assert!(
            !root
                .path()
                .join(format!("openspec/changes/archive/{TODAY}-{id}"))
                .exists()
        );
    }
    let result = fold(&root, "openspec:add-notifications", |_| {});
    assert_eq!(result.outcome, FoldOutcome::Applied);
    assert_eq!(
        result.files,
        [
            "openspec/changes/archive/2026-11-30-add-notifications/closure.toml",
            new
        ]
    );
    assert_eq!(text(&root, new), CREATED);
}

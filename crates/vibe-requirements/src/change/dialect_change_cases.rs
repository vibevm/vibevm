//! Dialect change discovery, pins and operation states.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS");

use super::*;
use std::fs;
use std::path::Path;
use vibe_dialect::Severity;

pub(super) const MANIFEST: &str = concat!(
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
pub(super) const SESSION: &str = concat!(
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
pub(super) const REMEMBER: &str = concat!(
    "## ADDED Requirements\n",
    "\n",
    "### Requirement: Remember me\n",
    "\n",
    "The system SHALL remember a signed-in user for 30 days.\n",
    "\n",
    "#### Scenario: Returning user\n",
    "\n",
    "- **WHEN** the user returns within 30 days\n",
    "- **THEN** the user is still signed in\n",
);
pub(super) const SHORTEN: &str = concat!(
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
pub(super) const RENAME: &str = concat!(
    "## RENAMED Requirements\n",
    "\n",
    "- FROM: ### Requirement: Idle timeout\n",
    "- TO: ### Requirement: Session timeout\n",
);
pub(super) const FEATURE: &str = "# Feature Specification: Remember me\n";
pub(super) const DOC: &str = "spec://org.acme/auth/openspec/session";

pub(super) fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// The project `org.acme/auth` with an OpenSpec row, a Spec Kit row at the
/// root, one capability spec, one feature, and the given change files below
/// `openspec/changes/`.
pub(super) fn project(changes: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    write(root.path(), "openspec/specs/session/spec.md", SESSION);
    write(root.path(), "specs/007-remember-me/spec.md", FEATURE);
    for (path, text) in changes {
        write(root.path(), &format!("openspec/changes/{path}"), text);
    }
    root
}

pub(super) fn read(root: &tempfile::TempDir) -> DialectChanges {
    read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap())
        .unwrap()
}

pub(super) fn states(read: &DialectChanges, id: &str) -> Vec<OperationState> {
    let change = read.changes.iter().find(|change| change.id == id).unwrap();
    dialect_operation_states(change, &read.documents)
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS"
)]
fn dialect_changes_are_read_into_the_model() {
    let read = read(&project(&[
        ("broken/specs/spec.md", "## ADDED Requirements\n"),
        ("remember-me/specs/session/spec.md", REMEMBER),
        ("shorten-idle-timeout/specs/session/spec.md", SHORTEN),
    ]));
    let changes: Vec<_> = read
        .changes
        .iter()
        .map(|c| {
            (
                c.id.as_str(),
                c.dialect.as_str(),
                c.edition.as_str(),
                c.mount.as_str(),
                c.directory.as_str(),
            )
        })
        .collect();
    assert_eq!(
        changes,
        [
            (
                "broken",
                "openspec",
                "2.2",
                "openspec",
                "openspec/changes/broken"
            ),
            (
                "remember-me",
                "openspec",
                "2.2",
                "openspec",
                "openspec/changes/remember-me"
            ),
            (
                "shorten-idle-timeout",
                "openspec",
                "2.2",
                "openspec",
                "openspec/changes/shorten-idle-timeout"
            ),
            (
                "007-remember-me",
                "speckit",
                "1.4",
                "speckit",
                "specs/007-remember-me"
            )
        ]
    );
    let add = &read.changes[1];
    let file = "openspec/changes/remember-me/specs/session/spec.md";
    assert_eq!(
        add.operations,
        [Operation {
            id: "op-add-a141df1ee0b8".into(),
            class: OperationClass::Add,
            target: format!("{DOC}#Remember_me"),
            parent: Some(format!("{DOC}#Requirements")),
            base: BasePin::Unpinned,
            to_key: None,
            reason: None,
            heir: None,
            payload: Some(file.into())
        }]
    );
    let payload = add.payload_of("op-add-a141df1ee0b8").unwrap();
    assert_eq!(payload.path, file);
    assert_eq!(payload.bytes, REMEMBER.as_bytes());
    assert_eq!(payload.section.id.as_deref(), Some("Remember_me"));
    assert_eq!(add.lowered.name, "remember-me");
    let [replace] = read.changes[2].operations.as_slice() else {
        panic!("expected one replace")
    };
    assert_eq!(replace.id, "op-replace-617b4267f15a");
    assert_eq!(replace.class, OperationClass::Replace);
    assert_eq!(replace.target, format!("{DOC}#Idle_timeout"));
    assert_eq!(replace.parent, None);
    assert_eq!(replace.base, BasePin::Unpinned);
    assert!(read.changes[3].operations.is_empty() && read.changes[3].payload.is_empty());
    assert!(read.changes[1..].iter().all(|c| c.diagnostics.is_empty()));
    let [error] = read.changes[0].diagnostics.as_slice() else {
        panic!("expected one diagnostic")
    };
    assert_eq!(error.severity, Severity::Error);
    assert_eq!(error.code, "unsupported-construct");
    assert_eq!(
        error.file.as_deref(),
        Some("openspec/changes/broken/specs/spec.md")
    );
    assert_eq!(error.start_line, None);
    assert!(
        error
            .message
            .starts_with("`changes/broken/specs/spec.md` is not read as a delta spec")
    );
    assert_eq!(
        read.documents.documents.keys().collect::<Vec<_>>(),
        ["openspec/session"]
    );
    let doc = read.documents.get("openspec/session").unwrap();
    assert_eq!(doc.path, "openspec/specs/session/spec.md");
    assert_eq!(doc.bytes, SESSION.as_bytes());
    assert!(
        read.documents
            .live_unit(&format!("{DOC}#Idle_timeout"))
            .is_some()
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION"
)]
fn dialect_operations_follow_their_pins() {
    let root = project(&[
        ("remember-me/specs/session/spec.md", REMEMBER),
        ("shorten-idle-timeout/specs/session/spec.md", SHORTEN),
    ]);
    let first = read(&root);
    let add = states(&first, "remember-me");
    assert_eq!(add.len(), 1);
    assert_eq!(add[0].id, "op-add-a141df1ee0b8");
    assert_eq!(add[0].freshness, Freshness::Unknown);
    assert!(!add[0].already_applied);
    assert_eq!(add[0].current, "absent");
    assert_eq!(change_freshness(&add), Freshness::Unknown);
    let digest = vibe_specdoc::unit_digest(
        first
            .documents
            .live_unit(&format!("{DOC}#Idle_timeout"))
            .unwrap(),
    );
    let id = "shorten-idle-timeout";
    write(
        root.path(),
        "openspec/changes/shorten-idle-timeout/vibe-change.toml",
        &pins(&digest),
    );
    let pinned = read(&root);
    let replace = pinned.changes.iter().find(|c| c.id == id).unwrap();
    assert_eq!(replace.operations[0].base, BasePin::Digest(digest.clone()));
    let fresh = states(&pinned, id);
    assert_eq!(fresh[0].freshness, Freshness::Fresh);
    assert!(!fresh[0].already_applied);
    assert_eq!(fresh[0].current, digest);
    write(
        root.path(),
        "openspec/specs/session/spec.md",
        &SESSION.replace("after 15 minutes", "after 20 minutes"),
    );
    let stale = states(&read(&root), id);
    assert_eq!(stale[0].freshness, Freshness::Stale);
    assert_ne!(stale[0].current, digest);
    assert_eq!(change_freshness(&stale), Freshness::Stale);
    assert_eq!(
        serde_json::to_value(&stale[0]).unwrap()["freshness"],
        "stale"
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#ALREADY-APPLIED")]
fn a_rename_takes_the_id_of_the_title_policy() {
    let root = project(&[("rename-idle-timeout/specs/session/spec.md", RENAME)]);
    let first = read(&root);
    let id = "rename-idle-timeout";
    assert_eq!(
        first.changes[0].operations,
        [Operation {
            id: "op-rename-617b4267f15a".into(),
            class: OperationClass::Rename,
            target: format!("{DOC}#Idle_timeout"),
            parent: None,
            base: BasePin::Unpinned,
            to_key: Some("Session timeout".into()),
            reason: None,
            heir: None,
            payload: None
        }]
    );
    let before = states(&first, id);
    assert_eq!(before[0].freshness, Freshness::Unknown);
    assert!(!before[0].already_applied);
    write(
        root.path(),
        "openspec/specs/session/spec.md",
        &SESSION.replace(
            "### Requirement: Idle timeout",
            "### Requirement: Session timeout",
        ),
    );
    let renamed = read(&root);
    assert!(
        renamed
            .documents
            .live_unit(&format!("{DOC}#Session_timeout"))
            .is_some()
    );
    let after = states(&renamed, id);
    assert!(after[0].already_applied);
    assert_eq!(change_freshness(&after), Freshness::Fresh);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS"
)]
fn an_edition_without_a_recipe_is_refused() {
    let root = project(&[]);
    write(
        root.path(),
        "vibe.toml",
        &MANIFEST.replace("edition = \"2.2\"", "edition = \"9.9\""),
    );
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let error = read_dialect_changes(&selected).unwrap_err();
    assert!(matches!(error, ModelError::UnsupportedEdition { .. }));
    assert!(error.to_string().starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES: unsupported-edition: the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read"));
    let empty = tempfile::tempdir().unwrap();
    write(
        empty.path(),
        "vibe.toml",
        "[project]\ngroup = \"org.acme\"\nname = \"auth\"\nversion = \"1.0.0\"\n",
    );
    assert_eq!(read(&empty), DialectChanges::default());
}

#[cfg(unix)]
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS"
)]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
fn a_link_inside_the_declared_directory_is_left_out() {
    let root = project(&[("remember-me/specs/session/spec.md", REMEMBER)]);
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "linked/specs/session/spec.md", SHORTEN);
    write(outside.path(), "billing/spec.md", SESSION);
    for (from, to) in [
        ("linked", "openspec/changes/linked"),
        ("billing", "openspec/specs/billing"),
    ] {
        std::os::unix::fs::symlink(outside.path().join(from), root.path().join(to)).unwrap();
    }
    let result = read(&root);
    assert_eq!(
        result
            .changes
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["remember-me", "007-remember-me"]
    );
    assert_eq!(
        result.documents.documents.keys().collect::<Vec<_>>(),
        ["openspec/session"]
    );
}

pub(super) fn pins(digest: &str) -> String {
    let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap().id();
    format!(
        "schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{digest}\"\n"
    )
}

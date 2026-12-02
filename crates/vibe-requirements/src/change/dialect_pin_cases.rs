//! OpenSpec pin plans computed from a captured change.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC");

use super::*;
use std::fs;
use std::path::Path;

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
const DELTA: &str = concat!(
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
    "\n",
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
const DOC: &str = "spec://org.acme/auth/openspec/session";
const PINS_PATH: &str = "openspec/changes/shorten/vibe-change.toml";

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    write(root.path(), "openspec/specs/session/spec.md", SESSION);
    write(
        root.path(),
        "openspec/changes/shorten/specs/session/spec.md",
        DELTA,
    );
    root
}

fn read(root: &tempfile::TempDir) -> DialectChanges {
    read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap())
        .unwrap()
}

fn plan(root: &tempfile::TempDir, refresh: bool) -> DialectPins {
    let read = read(root);
    let Ok(Named::Dialect(change)) = resolve(&read, "openspec:shorten") else {
        panic!("openspec:shorten names no dialect change");
    };
    plan_dialect_pins(&read, change, refresh).unwrap()
}

fn idle(root: &tempfile::TempDir) -> String {
    vibe_specdoc::unit_digest(
        read(root)
            .documents
            .live_unit(&format!("{DOC}#Idle_timeout"))
            .unwrap(),
    )
}

fn current() -> String {
    vibe_dialect::recipe("openspec", "2.2")
        .unwrap()
        .id()
        .to_string()
}

fn canonical(recipe: &str, replace_base: &str) -> String {
    format!(
        "schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{replace_base}\"\n"
    )
}

fn rows(pins: &DialectPins) -> Vec<(String, Option<String>, Option<String>)> {
    pins.report
        .operations
        .iter()
        .map(|row| (row.id.clone(), row.before.clone(), row.after.clone()))
        .collect()
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
fn pins_are_computed_and_written_in_canonical_form() {
    let root = project();
    let digest = idle(&root);
    let pins = plan(&root, false);
    assert_eq!(pins.path, PINS_PATH);
    assert!(!pins.refused);
    assert_eq!(pins.report.protocol, "vibe-change-pin/1");
    assert_eq!(pins.report.change, "shorten");
    assert!(pins.report.diagnostics.is_empty());
    assert_eq!(
        rows(&pins),
        [
            ("op-add-a141df1ee0b8".into(), None, Some("absent".into())),
            ("op-replace-617b4267f15a".into(), None, Some(digest.clone()))
        ]
    );
    let text = canonical(&current(), &digest);
    assert_eq!(pins.text.as_deref(), Some(text.as_str()));
    assert!(!root.path().join(PINS_PATH).exists());
    write(root.path(), PINS_PATH, &text);
    let again = plan(&root, false);
    assert_eq!(again.text, None);
    assert_eq!(
        rows(&again)[1],
        (
            "op-replace-617b4267f15a".into(),
            Some(digest.clone()),
            Some(digest)
        )
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
fn kept_pins_stay_and_refresh_recomputes() {
    let root = project();
    let digest = idle(&root);
    let old = format!("sha256:{}", "a".repeat(64));
    write(
        root.path(),
        PINS_PATH,
        &format!(
            "{}\n[[pin]]\ncapability = \"session\"\nclass = \"remove\"\nkey = \"Gone\"\nbase = \"sha256:{}\"\n",
            canonical(&current(), &old),
            "b".repeat(64)
        ),
    );
    let kept = plan(&root, false);
    assert_eq!(
        rows(&kept)[1],
        (
            "op-replace-617b4267f15a".into(),
            Some(old.clone()),
            Some(old.clone())
        )
    );
    assert_eq!(kept.text, Some(canonical(&current(), &old)));
    assert!(
        kept.report
            .diagnostics
            .iter()
            .any(|d| d.code == "unsupported-construct" && d.file.as_deref() == Some(PINS_PATH))
    );
    assert_eq!(plan(&root, true).text, Some(canonical(&current(), &digest)));
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
fn a_foreign_or_refused_file_needs_refresh() {
    let root = project();
    let digest = idle(&root);
    for text in [
        canonical("openspec/2.1#1", &digest),
        "schema = 7\n".to_string(),
    ] {
        write(root.path(), PINS_PATH, &text);
        let refused = plan(&root, false);
        assert!(refused.refused);
        assert_eq!(refused.text, None);
        let refreshed = plan(&root, true);
        assert!(!refreshed.refused);
        assert_eq!(refreshed.text, Some(canonical(&current(), &digest)));
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
fn a_change_is_planned_against_its_own_read() {
    let read = read(&project());
    assert!(matches!(
        resolve(&read, "openspec:missing"),
        Err(ModelError::NoChange { .. })
    ));
    let Ok(Named::Dialect(change)) = resolve(&read, "openspec:shorten") else {
        panic!("openspec:shorten names no dialect change")
    };
    assert!(plan_dialect_pins(&DialectChanges::default(), change, false).is_none());
    let [source] = read.sources.as_slice() else {
        panic!("expected one source")
    };
    assert_eq!(source.directory, "openspec");
    assert_eq!(source.mount, "openspec");
    assert_eq!(source.coordinate, "org.acme/auth");
    assert!(
        source
            .tree
            .files
            .iter()
            .any(|f| f.path == "specs/session/spec.md")
    );
}

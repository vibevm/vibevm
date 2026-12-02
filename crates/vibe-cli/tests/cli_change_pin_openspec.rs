//! `vibe change pin` on an OpenSpec change (PROP-082 PIN-COMMAND-FOR-OPENSPEC).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC");
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use vibe_test_support::UserScratch;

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

const PINS_PATH: &str = "openspec/changes/shorten/vibe-change.toml";
const RECIPE: &str = "openspec/2.2#1";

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

fn vibe(root: &Path, args: &[&str]) -> std::process::Output {
    UserScratch::new()
        .vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}

fn idle_digest(root: &Path) -> String {
    let read = vibe_requirements::change::read_dialect_changes(
        &vibe_workspace::Workspace::discover_selected(root).unwrap(),
    )
    .unwrap();
    vibe_specdoc::unit_digest(
        read.documents
            .live_unit("spec://org.acme/auth/openspec/session#Idle_timeout")
            .unwrap(),
    )
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
fn pin_writes_the_pins_file_of_an_openspec_change() {
    let root = project();
    let path = root.path();
    let digest = idle_digest(path);
    let before = snapshot(path);
    let missing = vibe(path, &["change", "pin", "openspec:missing"]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(snapshot(path), before);
    let out = vibe(path, &["change", "pin", "openspec:shorten"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).lines().next(),
        Some("change openspec:shorten: 2 pin(s) written")
    );
    let file = path.join(PINS_PATH);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        canonical(RECIPE, &digest)
    );
    let written = snapshot(path);
    let mut other_files = written.clone();
    other_files.remove(&file);
    assert_eq!(other_files, before);
    #[cfg(unix)]
    let inode = std::os::unix::fs::MetadataExt::ino(&fs::metadata(&file).unwrap());
    let again = vibe(path, &["--json", "change", "pin", "openspec:shorten"]);
    assert!(again.status.success());
    let report: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(report["protocol"], "vibe-change-pin/1");
    assert_eq!(report["change"], "shorten");
    assert_eq!(
        report["operations"][1],
        serde_json::json!({"id":"op-replace-617b4267f15a", "before":digest,"after":digest})
    );
    assert_eq!(snapshot(path), written);
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(&fs::metadata(&file).unwrap()),
        inode
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-DIALECT-STORAGE")]
fn a_foreign_pins_file_needs_refresh() {
    let root = project();
    let path = root.path();
    let digest = idle_digest(path);
    for refused in [
        canonical("openspec/2.1#1", &digest),
        "schema = 7\n".to_owned(),
    ] {
        write(path, PINS_PATH, &refused);
        let before = snapshot(path);
        let out = vibe(path, &["change", "pin", "openspec:shorten"]);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).lines().next(),
            Some("change openspec:shorten: 0 pin(s) written")
        );
        let out = vibe(path, &["--json", "change", "pin", "openspec:shorten"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["protocol"], "vibe-change-pin/1");
        assert_eq!(report["diagnostics"][0]["file"], PINS_PATH);
        assert_eq!(snapshot(path), before);
        let out = vibe(path, &["change", "pin", "openspec:shorten", "--refresh"]);
        assert!(out.status.success());
        assert_eq!(
            fs::read_to_string(path.join(PINS_PATH)).unwrap(),
            canonical(RECIPE, &digest)
        );
        assert!(!path.join("openspec/changes/shorten/delta.toml").exists());
    }
}

fn canonical(recipe: &str, replace_base: &str) -> String {
    format!(
        "schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{replace_base}\"\n"
    )
}

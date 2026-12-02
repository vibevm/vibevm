//! `vibe change close` on OpenSpec changes (PROP-082 CLOSE-FOR-OPENSPEC).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC");
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use vibe_core::manifest::change::{
    ClosureRecord, DialectPayload, OperationClass, dialect_delta_identity,
};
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

const SPEC: &str = "openspec/specs/session/spec.md";

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    write(root.path(), SPEC, SESSION);
    for (path, text) in files {
        write(root.path(), path, text);
    }
    root
}

fn vibe(root: &Path, args: &[&str]) -> Output {
    UserScratch::new()
        .vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

fn text(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap()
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

fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// The closure of the only archived change of `root`, and the archive directory.
fn closure(root: &Path) -> (String, ClosureRecord) {
    let archive = root.join("openspec/changes/archive");
    let mut names: Vec<String> = fs::read_dir(&archive)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 1, "one archived change");
    let name = names.remove(0);
    let record = ClosureRecord::parse_str(
        &fs::read_to_string(archive.join(&name).join("closure.toml")).unwrap(),
    )
    .unwrap();
    (name, record)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
fn close_archives_a_change_merged_by_hand_as_apply_would() {
    let files = [("openspec/changes/shorten/specs/session/spec.md", SHORTEN)];
    let applied = project(&files);
    let id = "openspec:shorten";
    let out = vibe(applied.path(), &["change", "apply", id, "--allow-unpinned"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let merged = project(&files);
    let path = merged.path();
    let baseline = SESSION.replace("15 minutes", "10 minutes");
    write(path, SPEC, &baseline);
    let selected = vibe_workspace::Workspace::discover_selected(path).unwrap();
    let change = vibe_requirements::change::read_dialect_changes(&selected)
        .unwrap()
        .changes
        .into_iter()
        .find(|c| c.id == "shorten")
        .unwrap();
    let first = today();
    let out = vibe(path, &["--json", "change", "close", id]);
    let last = today();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = json(&out);
    assert_eq!(report["protocol"], "vibe-change-close/1");
    assert_eq!(report["outcome"], "closed");
    assert_eq!(report["diagnostics"], serde_json::json!([]));
    assert_eq!(text(path, SPEC), baseline);
    assert!(!path.join("openspec/changes/shorten").exists());

    let (_, applied_record) = closure(applied.path());
    let (name, closed_record) = closure(path);
    assert!(name == format!("{first}-shorten") || name == format!("{last}-shorten"));
    assert_eq!(
        report["path"],
        format!("openspec/changes/archive/{name}/closure.toml")
    );
    assert_eq!(closed_record.change, "shorten");
    assert_eq!(closed_record.delta_identity, applied_record.delta_identity);
    assert_eq!(closed_record.operations, applied_record.operations);
    let block = SHORTEN.lines().skip(2).collect::<Vec<_>>().join("\n");
    assert_eq!(change.operations[0].class, OperationClass::Replace);
    assert_eq!(
        closed_record.delta_identity,
        dialect_delta_identity(
            "shorten",
            "org.acme/auth",
            ".",
            &[DialectPayload {
                operation: &change.operations[0],
                payload: block.as_bytes()
            }]
        )
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
fn close_refuses_a_change_that_is_not_applied() {
    let root = project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN)]);
    let path = root.path();
    let before = snapshot(path);
    let out = vibe(path, &["--json", "change", "close", "openspec:shorten"]);
    assert_eq!(out.status.code(), Some(1));
    let report = json(&out);
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report.get("path"), Some(&serde_json::Value::Null));
    assert_eq!(report["diagnostics"][0]["code"], "not-applied");
    let out = vibe(path, &["change", "close", "openspec:shorten"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "change openspec:shorten: refused\n  error not-applied openspec/specs/session/spec.md this operation is not applied\n"
    );
    assert_eq!(snapshot(path), before);
}

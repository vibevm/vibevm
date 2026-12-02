//! `vibe change apply` on OpenSpec changes (PROP-082 sections 9 and 10).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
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

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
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

const SPEC: &str = "openspec/specs/session/spec.md";
const SPECKIT_ROW: &str = concat!(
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
/// The text form of the plan of a change that cannot be folded.
const BROKEN_TEXT: &str = concat!(
    "change openspec:broken: freshness unknown, 0 operation(s)\n",
    "  error unsupported-construct openspec/changes/broken/specs/spec.md `changes/broken/specs/spec.md` is not read as a delta spec; move it to specs/<capability>/spec.md\n",
);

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

/// The UTC date as an archive name writes it.
fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

fn apply(root: &Path, id: &str, flags: &[&str], code: i32) -> serde_json::Value {
    let mut args = vec!["--json", "change", "apply", id];
    args.extend_from_slice(flags);
    let out = vibe(root, &args);
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    json(&out)
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC"
)]
fn apply_folds_an_openspec_change_and_archives_it() {
    let root = project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN)]);
    let path = root.path();
    let id = "openspec:shorten";
    assert!(vibe(path, &["change", "pin", id]).status.success());
    let before = snapshot(path);
    let plan = apply(path, id, &["--plan-only"], 0);
    assert_eq!(plan["protocol"], "vibe-fold-plan/1");
    assert_eq!(plan["change"], "shorten");
    assert_eq!(plan["freshness"], "fresh");
    let op = &plan["operations"][0];
    assert_eq!(op["id"], "op-replace-617b4267f15a");
    assert_eq!(op["outcome"], "apply");
    assert_eq!(snapshot(path), before);
    let first = today();
    let result = apply(path, id, &[], 0);
    let last = today();
    let day = if path
        .join(format!("openspec/changes/archive/{first}-shorten"))
        .is_dir()
    {
        first
    } else {
        last
    };
    let archive = format!("openspec/changes/archive/{day}-shorten");
    assert_eq!(result["protocol"], "vibe-fold-result/1");
    assert_eq!(result["outcome"], "applied");
    let applied = &result["operations"][0];
    assert_eq!(applied["outcome"], "applied");
    assert_eq!(applied["result"], op["planned"]);
    assert_eq!(
        result["files"],
        serde_json::json!([format!("{archive}/closure.toml"), SPEC])
    );
    assert_eq!(
        text(path, SPEC),
        SESSION.replace("15 minutes", "10 minutes")
    );
    assert!(!path.join("openspec/changes/shorten").exists());
    assert_eq!(
        text(path, &format!("{archive}/specs/session/spec.md")),
        SHORTEN
    );
    assert!(path.join(format!("{archive}/vibe-change.toml")).is_file());
    let closure = vibe_core::manifest::change::ClosureRecord::parse_str(&text(
        path,
        &format!("{archive}/closure.toml"),
    ))
    .unwrap();
    assert_eq!(closure.change, "shorten");
    assert_eq!(closure.operations.len(), 1);
    assert_eq!(closure.operations[0].base.as_deref(), op["base"].as_str());
    assert_eq!(
        closure.operations[0].result.as_deref(),
        applied["result"].as_str()
    );
    let out = vibe(path, &["change", "apply", id]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("no change `openspec:shorten` in this project")
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD"
)]
fn a_change_that_cannot_be_folded_writes_nothing() {
    let root = project(&[(
        "openspec/changes/broken/specs/spec.md",
        "## ADDED Requirements\n",
    )]);
    let path = root.path();
    let before = snapshot(path);
    let id = "openspec:broken";
    let plan = apply(path, id, &["--plan-only"], 1);
    assert_eq!(plan["freshness"], "unknown");
    assert_eq!(plan["operations"], serde_json::json!([]));
    assert_eq!(plan["diagnostics"][0]["severity"], "error");
    assert_eq!(
        plan["diagnostics"][0]["file"],
        "openspec/changes/broken/specs/spec.md"
    );
    let out = vibe(path, &["change", "apply", id, "--plan-only"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), BROKEN_TEXT);
    let result = apply(path, id, &[], 1);
    assert_eq!(result["outcome"], "refused");
    assert_eq!(result["operations"], serde_json::json!([]));
    assert_eq!(result["files"], serde_json::json!([]));
    assert_eq!(snapshot(path), before);
    let pin = vibe(path, &["--json", "change", "pin", id]);
    assert!(pin.status.success());
    assert_eq!(
        json(&pin)["diagnostics"][0]["code"],
        "unsupported-construct"
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]
fn an_existing_archive_refuses_and_a_dated_name_is_kept() {
    let root = project(&[
        ("openspec/changes/shorten/specs/session/spec.md", SHORTEN),
        (
            "openspec/changes/2026-01-02-tweak/specs/session/spec.md",
            SHORTEN,
        ),
    ]);
    let path = root.path();
    let first = chrono::Utc::now().date_naive();
    for day in [first, first.succ_opt().unwrap()] {
        fs::create_dir_all(path.join(format!("openspec/changes/archive/{day}-shorten"))).unwrap();
    }
    let before = snapshot(path);
    let result = apply(path, "openspec:shorten", &["--allow-unpinned"], 1);
    assert_eq!(result["outcome"], "refused");
    assert_eq!(result["files"], serde_json::json!([]));
    let diagnostic = result["diagnostics"].as_array().unwrap().last().unwrap();
    assert_eq!(diagnostic["code"], "target-exists");
    assert_eq!(diagnostic["severity"], "error");
    let file = diagnostic["file"].as_str().unwrap();
    assert!(file.starts_with("openspec/changes/archive/") && file.ends_with("-shorten"));
    assert_eq!(snapshot(path), before);
    let result = apply(path, "openspec:2026-01-02-tweak", &["--allow-unpinned"], 0);
    assert_eq!(
        result["files"],
        serde_json::json!([
            "openspec/changes/archive/2026-01-02-tweak/closure.toml",
            SPEC
        ])
    );
    assert!(
        path.join("openspec/changes/archive/2026-01-02-tweak/specs/session/spec.md")
            .is_file()
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-DIALECT")]
fn an_edition_without_a_patch_backend_is_not_folded() {
    let root = project(&[(
        "specs/007-remember-me/spec.md",
        "# Feature Specification: Remember me\n",
    )]);
    let path = root.path();
    write(path, "vibe.toml", &format!("{MANIFEST}{SPECKIT_ROW}"));
    let before = snapshot(path);
    let id = "speckit:007-remember-me";
    let plan = apply(path, id, &["--plan-only"], 1);
    assert_eq!(plan["operations"], serde_json::json!([]));
    assert_eq!(plan["diagnostics"][0]["code"], "unsupported-target-format");
    assert_eq!(
        plan["diagnostics"][0]["message"],
        "the dialect edition `speckit/1.4` has no patch backend, so its changes are not folded"
    );
    let result = apply(path, id, &[], 1);
    assert_eq!(result["outcome"], "refused");
    assert_eq!(snapshot(path), before);
}

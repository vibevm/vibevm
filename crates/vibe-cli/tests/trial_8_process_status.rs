//! Acceptance trial 8 (DESIGN section 16): `vibe process status` on an
//! OpenSpec change and on a Spec Kit feature gives the artifact states of
//! the standard process of each edition.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::json;
use vibe_test_support::UserScratch;

const MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.acme\"\n",
    "name = \"shop\"\n",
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
const ADD_REMEMBER_ME: &str = concat!(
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
const TEMPLATE: &str = concat!(
    "# Feature Specification: [FEATURE NAME]\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST remember a user for [NEEDS CLARIFICATION: how many days?].\n",
);

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (path, text) in [
        ("vibe.toml", MANIFEST),
        ("openspec/specs/session/spec.md", SESSION),
        (
            "openspec/changes/add-remember-me/proposal.md",
            "# Add remember me\n\n## Why\n\nUsers want to stay signed in.\n",
        ),
        (
            "openspec/changes/add-remember-me/specs/session/spec.md",
            ADD_REMEMBER_ME,
        ),
        ("openspec/changes/misplaced/proposal.md", "# Misplaced\n"),
        (
            "openspec/changes/misplaced/specs/session.md",
            "## ADDED Requirements\n\n### Requirement: Remember me\n\nThe system SHALL remember a signed-in user for 30 days.\n",
        ),
        ("specs/007-remember-me/spec.md", TEMPLATE),
        (
            "specs/007-remember-me/plan.md",
            "# Implementation Plan: Remember me\n",
        ),
        ("specs/café/spec.md", "# Café\n"),
    ] {
        write(root.path(), path, text);
    }
    root
}

fn vibe(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    user.vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

fn json_of(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

fn artifact(id: &str, state: &str, files: &[&str], missing: &[&str]) -> serde_json::Value {
    json!({"id": id, "state": state, "skipped": false, "files": files, "missing": missing})
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

fn success(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    let output = vibe(user, root, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn status(user: &UserScratch, root: &Path, id: &str) -> serde_json::Value {
    json_of(&success(
        user,
        root,
        &["--json", "process", "status", "--change", id],
    ))
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#STANDARD-PROCESS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-083#STANDARD-PROCESS")]
fn an_openspec_change_and_a_speckit_feature_follow_their_processes() {
    let user = UserScratch::new();
    let project = project();
    let root = project.path();
    let before = snapshot(root);
    let open = "add-remember-me";
    let kit = "speckit:007-remember-me";
    assert_eq!(
        status(&user, root, open),
        json!({
            "protocol":"vibe-process-status/1", "change":open, "directory":"openspec/changes/add-remember-me", "dialect":"openspec", "edition":"2.2", "mount":"openspec", "process":"spec-driven",
            "artifacts":[artifact("proposal","done",&["proposal.md"],&[]), artifact("specs","done",&["specs/session/spec.md"],&[]), artifact("design","ready",&[],&[]), artifact("tasks","waiting",&[],&["design"])]
        })
    );
    let output = success(&user, root, &["process", "status", "--change", kit]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "process-status: change=007-remember-me process=core dialect=speckit artifacts=3\nspec state=done files=1\nplan state=done files=1\ntasks state=ready files=0\n"
    );
    let refused = status(&user, root, "speckit:café");
    assert_eq!(refused["directory"], "specs/café");
    assert_eq!(
        refused["artifacts"][0],
        artifact("spec", "done", &["spec.md"], &[])
    );
    assert_eq!(snapshot(root), before);
    write(
        root,
        "openspec/changes/add-remember-me/design.md",
        "# Design\n",
    );
    write(
        root,
        "specs/007-remember-me/tasks.md",
        "# Tasks: Remember me\n",
    );
    let updated = status(&user, root, open);
    assert_eq!(
        updated["artifacts"][2],
        artifact("design", "done", &["design.md"], &[])
    );
    assert_eq!(
        updated["artifacts"][3],
        artifact("tasks", "ready", &[], &[])
    );
    assert_eq!(
        status(&user, root, kit)["artifacts"][2],
        artifact("tasks", "done", &["tasks.md"], &[])
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PROCESS-STATES-ARE-NOT-OPERATIONS"
)]
fn artifact_states_speak_about_files_not_operations() {
    let user = UserScratch::new();
    let project = project();
    let root = project.path();
    let list = String::from_utf8(success(&user, root, &["change", "list"]).stdout).unwrap();
    let lines: Vec<_> = list.lines().collect();
    assert_eq!(
        lines,
        [
            "openspec:add-remember-me",
            "openspec:misplaced (invalid)",
            "speckit:007-remember-me"
        ]
    );
    for line in lines {
        success(
            &user,
            root,
            &[
                "process",
                "status",
                "--change",
                line.strip_suffix(" (invalid)").unwrap_or(line),
            ],
        );
    }
    let id = "openspec:misplaced";
    assert_eq!(
        status(&user, root, id)["artifacts"][1],
        artifact("specs", "done", &["specs/session.md"], &[])
    );
    let check = vibe(&user, root, &["--json", "change", "check", id]);
    assert_eq!(check.status.code(), Some(1));
    let report = json_of(&check);
    let change = &report["changes"][0];
    assert_eq!(change["operations"], json!([]));
    assert_eq!(change.get("freshness"), Some(&serde_json::Value::Null));
    assert_eq!(change["diagnostics"][0]["code"], "unsupported-construct");
    assert_eq!(
        change["diagnostics"][0]["file"],
        "openspec/changes/misplaced/specs/session.md"
    );
}

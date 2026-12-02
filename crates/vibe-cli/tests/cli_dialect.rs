//! `vibe dialect list` and `vibe dialect check` (PROP-081 #DIALECT-COMMANDS).

use std::fs;

mod common;

use common::UserScratch;

#[test]
fn dialect_list_prints_the_registry() {
    let user = UserScratch::new();
    let output = user.vibe().args(["dialect", "list"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let expected: String = vibe_dialect::recipes()
        .iter()
        .map(|id| format!("{id}\n"))
        .collect();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    let json = user
        .vibe()
        .args(["dialect", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(json.status.code(), Some(0));
    let ids: Vec<String> = serde_json::from_slice(&json.stdout).unwrap();
    let names: Vec<String> = vibe_dialect::recipes()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(ids, names);
    let extra = user
        .vibe()
        .args(["dialect", "list", "extra"])
        .output()
        .unwrap();
    assert_eq!(extra.status.code(), Some(2));
}

fn project(sources: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        format!("[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{sources}"),
    )
    .unwrap();
    root
}

const UNREAD: &str = "[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '9.9'\nmount = 'openspec'\n";

#[test]
fn dialect_check_of_a_project_without_dialect_rows_is_empty() {
    let user = UserScratch::new();
    let root = project("");
    let output = user
        .vibe()
        .args(["dialect", "check", "--json", "--path"])
        .arg(root.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report,
        serde_json::json!({"protocol": "vibe-dialect-check/1", "sources": [], "diagnostics": []})
    );
}

#[test]
fn dialect_check_reports_an_edition_no_recipe_reads() {
    let user = UserScratch::new();
    let root = project(UNREAD);
    let message = "the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read; `vibe dialect list` shows the editions it reads";
    let json = user
        .vibe()
        .args(["dialect", "check", "--json", "--path"])
        .arg(root.path())
        .output()
        .unwrap();
    assert_eq!(json.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(
        report,
        serde_json::json!({
            "protocol": "vibe-dialect-check/1",
            "sources": [{
                "directory": "openspec", "dialect": "openspec", "edition": "9.9",
                "mount": "openspec", "recipe": null, "files": 0, "documents": 0, "changes": 0
            }],
            "diagnostics": [{
                "severity": "error", "code": "unsupported-edition", "message": message,
                "file": null, "start_line": null, "end_line": null, "address": null, "fix": null
            }]
        })
    );
    let text = user
        .vibe()
        .args(["dialect", "check", "--path"])
        .arg(root.path())
        .output()
        .unwrap();
    assert_eq!(text.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        format!(
            "dialect-check: sources=1 diagnostics=1 errors=1\nopenspec recipe=none files=0 documents=0 changes=0\nerror unsupported-edition - {message}\n"
        )
    );
    let quiet = user
        .vibe()
        .args(["dialect", "check", "--quiet", "--path"])
        .arg(root.path())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(quiet.stdout).unwrap(),
        "dialect-check: sources=1 diagnostics=1 errors=1\n"
    );
}

#[test]
fn dialect_check_of_a_path_that_is_no_project_refuses_without_a_report() {
    let user = UserScratch::new();
    let empty = tempfile::tempdir().unwrap();
    let output = user
        .vibe()
        .args(["dialect", "check", "--json", "--path"])
        .arg(empty.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr)
            .unwrap()
            .trim_end()
            .lines()
            .count(),
        1
    );
}

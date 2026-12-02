//! change_query over the changes of a dialect source (PROP-081 ##HOST-QUERIES-READ-SOURCES).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES");

use serde_json::json;
use std::fs;
use std::path::Path;
use vibe_mcp::tools::{ChangeQueryMcpTool, McpTool};
use vibe_mcp::{ServerContext, ToolError};
use vibe_requirements::change::{check_changes, list_changes, show_change};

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
const REMEMBER: &str = concat!(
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
        "openspec/changes/remember-me/specs/session/spec.md",
        REMEMBER,
    );
    root
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MCP-QUERY")]
fn show_list_and_check_return_dialect_changes() {
    let root = project();
    let ctx = ServerContext::new(root.path());
    let sel = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let expected = serde_json::to_value(show_change(&sel, "remember-me").unwrap()).unwrap();
    for id in ["remember-me", "openspec:remember-me"] {
        let output = ChangeQueryMcpTool
            .run(&json!({"mode":"show", "id":id}), &ctx)
            .unwrap();
        let shown = output.structured();
        assert_eq!(shown, &expected);
        assert_eq!(shown["protocol"], "vibe-dialect-change-report/1");
        assert_eq!(shown["mount"], "openspec");
    }
    let list = ChangeQueryMcpTool
        .run(&json!({"mode":"list"}), &ctx)
        .unwrap();
    assert_eq!(
        list.structured(),
        &serde_json::to_value(list_changes(&sel).unwrap()).unwrap()
    );
    assert_eq!(list.structured()["changes"][0]["mount"], "openspec");
    let check = ChangeQueryMcpTool
        .run(&json!({"mode":"check"}), &ctx)
        .unwrap();
    assert_eq!(
        check.structured(),
        &serde_json::to_value(check_changes(&sel, &[]).unwrap()).unwrap()
    );
    assert!(ChangeQueryMcpTool.descriptor().description.ends_with("for a change that a dialect recipe found, show returns the vibe-dialect-change-report/1 document."));
}

#[test]
fn an_unknown_dialect_change_is_not_found() {
    let root = project();
    let ctx = ServerContext::new(root.path());
    let result = ChangeQueryMcpTool.run(&json!({"mode":"show", "id":"openspec:nope"}), &ctx);
    assert!(
        matches!(result, Err(ToolError::NotFound(message)) if message.contains("no change `openspec:nope` in this project"))
    );
}

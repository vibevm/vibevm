#![cfg(test)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MCP-QUERY");

use serde_json::json;
use std::fs;
use vibe_mcp::{
    ServerContext, ToolError,
    tools::{ChangeQueryMcpTool, McpTool},
};
use vibe_requirements::change::{change_report, check_changes, list_changes};
use vibe_workspace::Workspace;

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const WORK: &str = "schema=1\n[[items]]\nid='work-a'\ntouches=['src/a.rs']\n[[items]]\nid='work-b'\npredecessors=['work-a']\nneeds=[{kind='verification',target='tests/a.rs'}]\n[[items]]\nid='work-c'\ntouches=['src/c.rs']\n";

fn fixture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )
    .unwrap();
    let dir = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("changes")
        .join(ID);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("change.toml"),
        format!(
            "{TEXT}\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("intent.md"),
        "# Intent\n@fact:INTENT Shared intent.\n",
    )
    .unwrap();
    fs::write(
        dir.join("acceptance.md"),
        "# Acceptance\n@fact:ACCEPT Local criterion.\n",
    )
    .unwrap();
    fs::write(dir.join("work.toml"), WORK).unwrap();
    root
}

#[test]
fn change_query_show_returns_the_library_report() {
    let root = fixture();
    let ctx = ServerContext::new(root.path());
    let sel = Workspace::discover_selected(root.path()).unwrap();
    let output = ChangeQueryMcpTool
        .run(&json!({"mode":"show", "id":ID}), &ctx)
        .unwrap();
    assert!(!output.is_error());
    assert_eq!(
        output.structured(),
        &serde_json::to_value(change_report(&sel, ID).unwrap()).unwrap()
    );
}

#[test]
fn change_query_list_and_check_return_the_library_documents() {
    let root = fixture();
    let ctx = ServerContext::new(root.path());
    let sel = Workspace::discover_selected(root.path()).unwrap();
    let list = ChangeQueryMcpTool
        .run(&json!({"mode":"list"}), &ctx)
        .unwrap();
    assert_eq!(
        list.structured(),
        &serde_json::to_value(list_changes(&sel).unwrap()).unwrap()
    );
    let check = ChangeQueryMcpTool
        .run(&json!({"mode":"check"}), &ctx)
        .unwrap();
    assert_eq!(
        check.structured(),
        &serde_json::to_value(check_changes(&sel, &[]).unwrap()).unwrap()
    );
    let missing = "chg-00000000000000000000000000000000";
    let failed = ChangeQueryMcpTool
        .run(&json!({"mode":"check", "ids":[missing]}), &ctx)
        .unwrap();
    assert!(!failed.is_error());
    assert_eq!(failed.structured()["passed"], false);
    assert_eq!(
        failed.structured(),
        &serde_json::to_value(check_changes(&sel, &[missing.into()]).unwrap()).unwrap()
    );
}

#[test]
fn change_query_refuses_unknown_members_before_reading() {
    let root = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(root.path());
    for input in [
        json!({"mode":"list", "path":"elsewhere"}),
        json!({"mode":"show"}),
        json!({"mode":"list", "id":ID}),
        json!({"mode":"list", "ids":[ID]}),
        json!({"mode":"show", "id":ID, "ids":[ID]}),
        json!({"mode":"check", "id":ID}),
        json!({"mode":"other"}),
        json!(["list"]),
        json!(null),
    ] {
        assert!(
            matches!(
                ChangeQueryMcpTool.run(&input, &ctx),
                Err(ToolError::InvalidArguments(_))
            ),
            "{input}"
        );
    }
}

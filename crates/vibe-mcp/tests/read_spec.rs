#![cfg(test)]

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");

use serde_json::json;
use vibe_mcp::tools::{McpTool, ReadSpecMcpTool};
use vibe_mcp::{ServerContext, ToolError, default_tools};

fn fixture() -> (tempfile::TempDir, ServerContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::write(
        dir.join("vibe.toml"),
        "[project]\nname = \"host\"\ngroup = \"org.demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let common = dir.join("vibevm/vibespecs/common");
    std::fs::create_dir_all(&common).unwrap();
    std::fs::write(
        common.join("OWN.md"),
        "# Own {#root}\n\n## Commits {#commits}\n\nCOMMIT_RULES\n",
    )
    .unwrap();
    let ctx = ServerContext::with_store_root(dir.to_path_buf(), dir.join("store-root"));
    (tmp, ctx)
}

#[test]
fn read_spec_is_registered_in_default_tools() {
    assert!(
        default_tools()
            .iter()
            .any(|tool| tool.descriptor().name == "read_spec")
    );
}

#[test]
fn read_spec_returns_the_library_report() {
    let (dir, ctx) = fixture();
    let address = "spec://org.demo/host/common/OWN#commits";
    let output = ReadSpecMcpTool
        .run(&json!({"address": address}), &ctx)
        .unwrap();
    let report =
        vibe_workspace::spec_section::read(dir.path(), address, Default::default()).unwrap();
    assert!(!output.is_error());
    assert_eq!(output.structured(), &serde_json::to_value(report).unwrap());
    assert_eq!(output.structured()["disposition"], "authored");
}

#[test]
fn read_spec_refusal_names_kind() {
    let (_dir, ctx) = fixture();
    let output = ReadSpecMcpTool
        .run(&json!({"address": "spec://no.such/pkg/X#a"}), &ctx)
        .unwrap();
    assert!(output.is_error());
    assert_eq!(output.structured()["kind"], "not-installed");
    assert_eq!(output.structured()["ok"], false);
    assert_eq!(output.structured()["error"], output.text());
}

#[test]
fn read_spec_rejects_unknown_argument() {
    let (_dir, ctx) = fixture();
    let result = ReadSpecMcpTool.run(
        &json!({"address": "spec://org.demo/host/common/OWN", "extra": 1}),
        &ctx,
    );
    assert!(matches!(result, Err(ToolError::InvalidArguments(_))));
}

#[test]
fn skill_template_names_read_spec() {
    assert!(
        include_str!("../src/skill_template.md").contains("read_spec(address, expand_embeds?)")
    );
}

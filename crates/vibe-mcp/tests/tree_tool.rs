use vibe_test_support as _;

use serde_json::{Value, json};
use vibe_mcp::tools::{McpTool, TreeMcpTool, default_tools};
use vibe_mcp::{ServerContext, ToolError, dispatch_one};

fn project() -> (tempfile::TempDir, ServerContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(vibe_core::layout::current_boot_dir())).unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        "[project]\nname = \"lane\"\nversion = \"0.1.0\"\nspec_format = \"xml\"\n",
    )
    .unwrap();
    let ctx = ServerContext::new(dir.path());
    (dir, ctx)
}

#[test]
fn tree_is_registered_with_a_closed_empty_input_schema() {
    assert!(
        default_tools()
            .iter()
            .any(|tool| tool.descriptor().name == "tree")
    );
    assert_eq!(
        TreeMcpTool.descriptor().input_schema,
        json!({"type":"object", "properties":{}, "additionalProperties":false})
    );
    assert!(vibe_mcp::install::SKILL_TEMPLATE.contains("**`tree()`**"));
}

#[test]
fn tree_call_returns_the_schema_v1_document_without_envelope() {
    let (dir, ctx) = project();
    let reply = dispatch_one(ctx, &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tree","arguments":{}}}).to_string()).expect("a reply");
    let v: Value = serde_json::from_str(&reply).unwrap();
    assert!(v["error"].is_null(), "{v}");
    assert_eq!(v["result"]["isError"], false);
    let mut sc = v["result"]["structuredContent"].clone();
    assert!(sc.is_object());
    for key in ["ok", "command", "invoked_by", "unattended"] {
        assert!(sc.get(key).is_none());
    }
    assert_eq!(sc["schema_version"], 1);
    let schema = serde_json::from_str(include_str!(
        "../../vibe-cli/resources/package-tree.schema.v1.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<_> = validator
        .iter_errors(&sc)
        .map(|err| err.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let tree =
        vibe_workspace::tree::build_tree_bound(dir.path(), vibe_core::manifest::SpecFormat::Xml)
            .unwrap();
    assert_eq!(tree.boot.static_lane_name, "STATIC.xml");
    let mut expected = serde_json::to_value(tree).unwrap();
    expected.as_object_mut().unwrap().remove("generated_at");
    sc.as_object_mut().unwrap().remove("generated_at");
    assert_eq!(sc, expected);
}

#[test]
fn tree_refuses_any_argument() {
    let (_dir, ctx) = project();
    assert!(
        matches!(TreeMcpTool.run(&json!({"path":"elsewhere"}), &ctx), Err(ToolError::InvalidArguments(msg)) if msg.contains("`tree` takes no arguments") && msg.contains("path"))
    );
    assert!(matches!(
        TreeMcpTool.run(&json!(5), &ctx),
        Err(ToolError::InvalidArguments(_))
    ));
    assert!(TreeMcpTool.run(&Value::Null, &ctx).is_ok());
}

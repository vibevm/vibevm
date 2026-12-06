//! Check strict argument decoding across the built-in tool registry.
use vibe_test_support as _;

use serde_json::{Value, json};
use vibe_mcp::tools::{
    AgenticExplainMcpTool, ListToolsMcpTool, MaterialiseSubskillMcpTool, McpTool,
    QueryPackageMcpTool, ReadSubskillMcpTool,
};
use vibe_mcp::{ServerContext, ToolError, default_tools};

#[test]
fn query_package_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = QueryPackageMcpTool.run(&json!({"name":"org.vibevm/wal","version":"1"}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("version: unknown field")),
        "{result:?}"
    );
}

#[test]
fn read_subskill_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = ReadSubskillMcpTool.run(
        &json!({"package":"org.vibevm/wal","subskill_path":"stack/rust","delivery":"eager"}),
        &ctx,
    );
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("delivery: unknown field")),
        "{result:?}"
    );
}

#[test]
fn materialise_subskill_refuses_a_string_force() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = MaterialiseSubskillMcpTool.run(
        &json!({"package":"org.vibevm/wal","subskill_path":"stack/rust","force":"yes"}),
        &ctx,
    );
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("force: invalid type")),
        "{result:?}"
    );
}

#[test]
fn list_tools_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = ListToolsMcpTool.run(&json!({"verbose":true}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("verbose: unknown field")),
        "{result:?}"
    );
}

#[test]
fn agentic_explain_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = AgenticExplainMcpTool.run(&json!({"verbose":true}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("verbose: unknown field")),
        "{result:?}"
    );
}

#[test]
fn agentic_explain_accepts_null_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    assert!(AgenticExplainMcpTool.run(&Value::Null, &ctx).is_ok());
}

#[test]
fn query_package_null_arguments_report_the_missing_name() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = QueryPackageMcpTool.run(&Value::Null, &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m == "missing field `name`"),
        "{result:?}"
    );
}

#[test]
fn every_default_tool_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let subskill = json!({"package":"org.vibevm/wal","subskill_path":"stack/rust"});
    let id = vibe_workflow::state::session_id("sweep").unwrap();
    let status = json!({"session":id,"destination":"storage"});
    let next = json!({"session":id,"issued_generation":1,"evidence":"e","ack":"inspect","destination":"store"});
    let decide = json!({"session":id,"step":"inspect","issued_generation":1,"actor":"human","proof":"p","confirm_digest":"0".repeat(64)});
    let relocate = json!({"session":id,"step":"inspect","issued_generation":1,"to":"custom","destination":"store"});
    let start = json!({"track":"import","creation_key":"sweep","request":"choice","control_level":"strict","storage":"private"});
    let mut cases = [
        (
            "plan_manifest_migration",
            json!({"schema":1,"source_text":""}),
            false,
        ),
        (
            "manifest_migration_operation",
            json!({"schema":1,"operation":"inspect","operation_id":"sweep","authority":{"project_root":"/sweep/project","recovery_store_root":"/sweep/recovery","target_relative":"vibe.toml","scope":"owned_authored_file"}}),
            false,
        ),
        ("query_package", json!({"name":"org.vibevm/wal"}), true),
        (
            "configuration_preview",
            json!({"package":"org.vibevm/wal"}),
            false,
        ),
        (
            "configuration_preview_v2",
            json!({"protocol":"vibe-ordinary-integer-preview/2","package":"org.vibevm/wal"}),
            false,
        ),
        ("read_subskill", subskill.clone(), true),
        ("materialise_subskill", subskill, true),
        ("agentic_explain", json!({}), true),
        ("explain", json!({"target":"x"}), true),
        ("query", json!({}), true),
        ("select", json!({"where":"kind:fn"}), true),
        ("where_context", json!({"query":"needle"}), true),
        (
            "coverage_query",
            json!({"prefix":"spec://org.acme/auth"}),
            true,
        ),
        ("list_tools", json!({}), true),
        ("tree", json!({}), true),
        ("lifecycle_tasks", json!({}), true),
        ("lifecycle_run", json!({"phase":"install"}), true),
        ("requirements_query", json!({}), true),
        ("units_query", json!({}), true),
        ("read_doc", json!({"address":"x"}), false),
        (
            "read_spec",
            json!({"address":"spec://org.demo/pkg/X#a"}),
            true,
        ),
        ("change_query", json!({"mode":"list"}), true),
        ("change_review", json!({"id":"001-desk"}), true),
        ("workflow_status", status, true),
        ("workflow_start", start, true),
        ("workflow_next", next, true),
        ("workflow_move", relocate, true),
        ("workflow_decide", decide, true),
        ("workflow_diagnose", json!({}), true),
        ("workflow_slop", json!({"auto_control":"advisory"}), true),
        ("process_status", json!({"change":"001-desk"}), true),
    ];
    cases.sort_by_key(|row| row.0);
    let mut tools: Vec<_> = default_tools()
        .into_iter()
        .map(|tool| (tool.descriptor().name, tool))
        .collect();
    tools.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        cases.each_ref().map(|row| row.0).as_slice(),
        tools
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        "default tools and strict argument cases differ"
    );
    for ((name, mut args, names_member), (_, tool)) in cases.into_iter().zip(tools) {
        if name.starts_with("workflow_") {
            let schema = tool.descriptor().input_schema;
            let extra = match name {
                "workflow_next" => "adopt_import commit_digest verdict_input",
                "workflow_start" => "destination",
                "workflow_slop" => "baseline scope",
                _ => "",
            };
            let properties = schema["properties"].as_object().unwrap();
            let supplied = args.as_object().unwrap();
            assert_eq!(
                supplied.len() + extra.split_whitespace().count(),
                properties.len()
            );
            assert!(
                properties
                    .keys()
                    .all(|k| supplied.contains_key(k) || extra.split_whitespace().any(|e| e == k))
            );
            assert!(jsonschema::validator_for(&schema).unwrap().is_valid(&args));
        }
        args["__unexpected__"] = json!(true);
        let error = tool.run(&args, &ctx).expect_err(name);
        assert!(
            matches!(
                error,
                ToolError::InvalidArguments(_)
                    | ToolError::StructuredPreflight { .. }
                    | ToolError::OperationPreflight { .. }
            ),
            "{name}: {error}"
        );
        if names_member {
            assert!(
                error.to_string().contains("__unexpected__"),
                "{name}: {error}"
            );
        }
    }
}

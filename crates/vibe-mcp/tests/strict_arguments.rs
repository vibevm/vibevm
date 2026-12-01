//! Argument validation for the traceability tools happens before map access.
use serde_json::{Value, json};
use vibe_mcp::tools::{ExplainMcpTool, McpTool, QueryMcpTool, SelectMcpTool};
use vibe_mcp::{ServerContext, ToolError};
use vibe_test_support as _;

#[test]
fn query_refuses_a_string_limit() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = QueryMcpTool.run(&json!({"limit":"10"}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("limit: invalid type")),
        "{result:?}"
    );
}

#[test]
fn query_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = QueryMcpTool.run(&json!({"unexpected":true}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("unexpected: unknown field")),
        "{result:?}"
    );
}

#[test]
fn query_refuses_limit_zero() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = QueryMcpTool.run(&json!({"limit":0}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m == "limit: must be at least 1"),
        "{result:?}"
    );
}

#[test]
fn explain_refuses_a_string_json() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = ExplainMcpTool.run(&json!({"target":"x", "json":"true"}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("json: invalid type")),
        "{result:?}"
    );
}

#[test]
fn select_refuses_an_unknown_member() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ServerContext::new(dir.path());
    let result = SelectMcpTool.run(&json!({"where":"kind:fn","depth":1}), &ctx);
    assert!(
        matches!(&result, Err(ToolError::InvalidArguments(m)) if m.starts_with("depth: unknown field")),
        "{result:?}"
    );
}

#[test]
fn query_wrong_limit_is_an_error_result_through_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"query","arguments":{"limit":"wrong"}}}).to_string();
    let reply = vibe_mcp::dispatch_one(ServerContext::new(dir.path()), &req).unwrap();
    let v: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(v["result"]["isError"], true, "{v}");
    assert!(
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("invalid arguments: limit: invalid type"),
        "{v}"
    );
}

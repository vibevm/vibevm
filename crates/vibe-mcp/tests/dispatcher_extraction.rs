//! Wire-level regression coverage for dispatcher extraction.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");

use serde_json::Value;
use specmark::spec;
use vibe_mcp::{ServerContext, dispatch_one};

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
fn extracted_dispatcher_preserves_wire_contract() {
    let temp = tempfile::tempdir().unwrap();
    let request = |line, id: u64| {
        let response = dispatch_one(ServerContext::new(temp.path()), line).unwrap();
        let wire: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(wire["jsonrpc"], "2.0");
        assert_eq!(wire["id"], id);
        wire
    };

    let init = request(r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#, 1);
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init["result"]["serverInfo"]["name"], "vibe-mcp");
    assert_eq!(
        init["result"]["capabilities"]["tools"]["listChanged"],
        false
    );

    let list = request(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, 2);
    assert!(
        list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "agentic_explain")
    );
    let missing = request(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}"#,
        3,
    );
    assert_eq!(missing["error"]["code"], -32601);

    let explain = request(
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"agentic_explain","arguments":{}}}"#,
        4,
    );
    let result = &explain["result"];
    assert_eq!(result["isError"], false);
    let content = &result["content"][0];
    assert_eq!(content["type"], "text");
    let text: Value = serde_json::from_str(content["text"].as_str().unwrap()).unwrap();
    let structured = &result["structuredContent"];
    assert_eq!(*structured, text);
    assert_eq!(structured["delivery"], "inline");
    assert_eq!(structured["source"], "agentic explain");
    assert_eq!(structured["title"], "Explain this project");
    assert_eq!(
        structured["instruction"],
        r#"Detected in this project: neither README.md nor vibe.toml found.

Explain this project to a developer seeing it for the first time, in at most three short paragraphs of plain prose.

Work from these sources, in priority order:
1. `README.md` at the project root — read it and summarise what the project is and does.
2. `vibe.toml`, if present — fold in what its structure reveals: the package `kind`, what the project `requires`, and what it `provides`.

If `README.md` is absent, say so in one clause and explain from `vibe.toml` alone. If neither is present, state that the project carries no description and stop. Do not invent features the sources do not support — prefer "the sources don't say" over guessing. Lead with the explanation; no preamble."#
    );
    assert!(!temp.path().join(".vibe/agentic/command.md").exists());

    let lines = include_str!("../src/lib.rs").lines().count();
    assert!(lines < 510, "expected lib.rs below 510 lines; got {lines}");
}

use std::fs;

use serde_json::{Value, json};

use super::support::{append, context, dispatch, project};

fn build_frames(token: Option<Value>) -> Vec<Value> {
    let root = project("");
    append(
        root.path(),
        r#"
[[extension]]
id = "first"
point = "phase:build"
handler = { kind = "builtin", name = "log" }
config = { message = "FIRST-RAN" }
"#,
    );
    let mut params = json!({"name":"lifecycle_run", "arguments":{"phase":"build"}});
    if let Some(token) = token {
        params["_meta"] = json!({"progressToken": token});
    }
    let request = json!({"jsonrpc":"2.0", "id":7, "method":"tools/call", "params":params});
    vibe_mcp::dispatch_one(context(root.path()), &request.to_string())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn progress_token_streams_notifications_before_the_response() {
    for token in [json!("tok-1"), json!(-7), json!(u64::MAX)] {
        let frames = build_frames(Some(token.clone()));
        let (response, notifications) = frames.split_last().unwrap();
        assert_eq!(response["id"], 7);
        assert_eq!(response["result"]["isError"], false);
        let mut previous = 0;
        let mut saw_contribution = false;
        for frame in notifications {
            assert_eq!(frame["method"], "notifications/progress");
            let params = &frame["params"];
            assert_eq!(params["progressToken"], token);
            let sequence = params["progress"].as_u64().unwrap();
            assert!(sequence > previous);
            previous = sequence;
            assert!(!params["message"].as_str().unwrap().is_empty());
            assert!(params.get("total").is_none());
            let event = &params["_meta"]["org.vibevm/progress-event"];
            assert_eq!(event["protocol"], "vibe-progress-event/1");
            assert_eq!(event["seq"], sequence);
            saw_contribution |= event["kind"] == "start"
                && event["label"] == "Running contribution org.demo/demo#first";
        }
        assert!(saw_contribution);
    }
}

#[test]
fn no_progress_token_sends_only_the_response() {
    for token in [None, Some(json!(null)), Some(json!(1.5)), Some(json!(true))] {
        let frames = build_frames(token);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["id"], 7);
        assert_eq!(frames[0]["result"]["isError"], false);
    }
}

#[test]
fn captured_script_stdout_stays_inside_one_parseable_jsonrpc_frame() {
    let project = project("");
    fs::create_dir_all(project.path().join("scripts")).unwrap();
    fs::write(
        project.path().join("scripts/run.sh"),
        "echo MCP-CAPTURE-MARKER\nprintf '%s' '{\"artifacts\":[],\"envelope\":1,\"status\":\"ok\",\"tasks\":[]}' > \"$VIBE_REPLY\"\n",
    )
    .unwrap();
    fs::write(
        project.path().join("scripts/run.ps1"),
        "Write-Output 'MCP-CAPTURE-MARKER'\n'{\"artifacts\":[],\"envelope\":1,\"status\":\"ok\",\"tasks\":[]}' | Set-Content -NoNewline $env:VIBE_REPLY\n",
    )
    .unwrap();
    append(
        project.path(),
        r#"
[[extension]]
id = "phase-script"
point = "phase:build"
handler = { kind = "script", base = "scripts/run" }
inputs = ["scripts/**"]
"#,
    );

    let response = dispatch(context(project.path()), json!({ "phase": "build" }));
    assert_eq!(response["result"]["isError"], false);
    let contributions = response["result"]["structuredContent"]["contributions"]
        .as_array()
        .unwrap();
    assert!(contributions.iter().any(|row| {
        row["stdout"]
            .as_str()
            .is_some_and(|stdout| stdout.contains("MCP-CAPTURE-MARKER"))
    }));
    // `dispatch` parsed the server's complete output as exactly one JSON value.
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 7);
}

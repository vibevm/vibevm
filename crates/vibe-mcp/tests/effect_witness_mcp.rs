#![deny(unsafe_code)]
use serde_json::{Value, json};
use vibe_mcp::catalog::{Ledger, settings::ServerSettings};
fn settings(extra: Value) -> ServerSettings {
    let mut v = json!({"server_name_and_transport":{"name":"docs","transport":"command"},"command_launch_details":{"program":"docs"},"http_connection_details":{"url":"https://example.org"}});
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(v).unwrap()
}
fn launch(extra: Value) -> Value {
    let dir = private_dir();
    settings(extra)
        .register(dir.path(), "one", 0)
        .unwrap()
        .launch("two", "codex")
        .unwrap()["mcpServers"]
        .clone()
}
#[test]
// effect-witness: SET-MCP-SERVER-NAME-AND-TRANSPORT
fn transport() {
    assert_eq!(launch(json!({}))["docs"]["args"][2], "exec");
    assert_eq!(
        launch(json!({"server_name_and_transport":{"name":"web","transport":"http"}}))["web"]["args"]
            [2],
        "connect"
    );
}
#[test]
// effect-witness: SET-MCP-SHARED-PROCESS
fn shared() {
    for (shared, action) in [(false, "exec"), (true, "connect")] {
        assert_eq!(
            launch(json!({"shared_process":shared}))["docs"]["args"][2],
            action
        );
    }
}
#[test]
// effect-witness: SET-MCP-WORKSPACE-SCOPE
fn scope() {
    for scoped in [false, true] {
        assert_eq!(
            launch(json!({"workspace_scope":scoped}))["docs"].is_null(),
            scoped
        );
    }
}
#[test]
// effect-witness: SET-MCP-PER-AGENT-ENABLEMENT
fn enabled() {
    for on in [false, true] {
        assert_eq!(
            launch(json!({"per_agent_enablement":{"codex":on}}))["docs"].is_object(),
            on
        );
    }
}
#[test]
// effect-witness: SET-MCP-COMMAND-LAUNCH-DETAILS
fn command() {
    let d = private_dir();
    assert!(
        settings(json!({"command_launch_details":{"program":" "}}))
            .register(d.path(), "one", 0)
            .is_err()
    );
    assert!(
        settings(json!({"command_launch_details":{"program":"tool"}}))
            .register(d.path(), "one", 0)
            .unwrap()
            .launch("one", "codex")
            .unwrap()["mcpServers"]["docs"]
            .is_object()
    );
}
#[test]
// effect-witness: SET-MCP-HTTP-CONNECTION-DETAILS
fn endpoint() {
    let d = private_dir();
    let register = |url: &str| {
        settings(json!({"server_name_and_transport":{"name":"docs","transport":"http"},"http_connection_details":{"url":url}})).register(d.path(),"one",0)
    };
    assert!(register("file:///local").is_err());
    assert_eq!(
        register("https://example.org/mcp")
            .unwrap()
            .launch("one", "codex")
            .unwrap()["mcpServers"]["docs"]["args"][2],
        "connect"
    );
}
#[test]
// effect-witness: SET-MCP-AGENT-FILE-SYNC-CONSENT
fn sync() {
    let d = private_dir();
    let mut current = json!({});
    let desired = serde_json::from_value(launch(json!({}))).unwrap();
    let (digest, next, _) = Ledger::default().plan(&current, desired).unwrap();
    for on in [false, true] {
        let result = settings(json!({"agent_file_sync_consent":on})).sync(
            d.path(),
            &mut current,
            serde_json::from_value(launch(json!({}))).unwrap(),
            &digest,
        );
        assert_eq!(result.is_ok(), on);
        assert_eq!(current, if on { next.clone() } else { json!({}) });
    }
}

fn private_dir() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    d
}

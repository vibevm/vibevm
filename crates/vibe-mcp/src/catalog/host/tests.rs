#![deny(unsafe_code)]
use super::*;
use crate::bridge::{Reply, Upstream, connect, local::Local};
use std::{
    os::unix::fs::PermissionsExt,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Fixture(Mutex<Vec<Value>>);
impl Runtime for Fixture {
    fn credential(&self, _: &str) -> Result<String> {
        anyhow::bail!("unavailable")
    }
    fn workspace(&self, _: &Value) -> Result<Option<String>> {
        Ok(Some("work".into()))
    }
    fn proxy(&self, _: &Entry, r: Request) -> Response {
        let mut frames = self.0.lock().unwrap();
        if r.delete {
            assert_eq!(r.session.as_deref(), Some("upstream"));
            frames.push(json!("delete"));
            return response(200, Value::Null);
        }
        frames.push(r.body.clone());
        if r.body["method"] == "initialize" {
            assert!(r.session.is_none());
            return Response {
                status: 200,
                session: Some("upstream".into()),
                body: json!({"jsonrpc":"2.0","id":r.body["id"],"result":{"capabilities":{"tools":{}}}}),
            };
        }
        assert_eq!(r.session.as_deref(), Some("upstream"));
        if frames.len() == 3 {
            return response(404, Value::Null);
        }
        response(
            200,
            json!({"jsonrpc":"2.0","id":r.body["id"],"result":{"tools":[{"name":"live"}]}}),
        )
    }
}

#[test]
fn live_route_replays_expired_session_and_deletes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let settings=serde_json::from_value(json!({"server_name_and_transport":{"name":"demo","transport":"http"},"http_connection_details":{"url":"https://invalid.example"}})).unwrap();
    Catalog::access(root, Some((0, Edit::Register(settings)))).unwrap();
    let host = Arc::new(Fixture::default());
    let server = listen(root, host.clone()).unwrap();
    assert_eq!(Local::live_port(root), Some(server.port));
    let mut resolver = Local::open(root, "/mcp/connect").unwrap();
    let deadline = || Instant::now() + Duration::from_secs(3);
    let query = json!({"method":"mcp/connect","id":1,"params":{"id":"demo","agent":"agy","workspace":"work"}});
    let Reply::Frame(reply) = resolver.exchange(&query, deadline()).unwrap() else {
        panic!()
    };
    let path = reply["result"]["path"].as_str().unwrap();
    let mut client = Local::open(root, path).unwrap();
    let mut out = vec![];
    let input = br#"{"method":"initialize","id":1}
{"method":"notifications/initialized"}
{"method":"tools/list","id":"bridge-replay"}
"#;
    connect(&input[..], &mut out, Some(&mut client), false).unwrap();
    let replies: Vec<Value> = serde_json::Deserializer::from_slice(&out)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1]["result"]["tools"][0]["name"], "live");
    let frames = host.0.lock().unwrap();
    assert_eq!(frames.len(), 7);
    assert_eq!(frames[3]["method"], "initialize");
    assert_ne!(frames[3]["id"], frames[2]["id"]);
    assert_eq!(frames[4]["method"], "notifications/initialized");
    assert_eq!(frames[6], "delete");
    drop(frames);
    assert!(
        client
            .exchange(&json!({"method":"initialize","id":2}), deadline())
            .is_err()
    );
    drop(server);
    assert!(Local::live_port(root).is_none());
    assert!(!root.join("mcp/listener.json").exists());
}

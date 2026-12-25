#![deny(unsafe_code)]
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpStream,
};
use vibe_agents_stand::*;
fn server() -> Stand {
    Stand::start(DEFAULT_DIR, 0., "claude").unwrap()
}
fn send(s: &Stand, path: &str, body: V) -> String {
    let mut socket = TcpStream::connect(s.address).unwrap();
    let method = if path == "models" { "GET" } else { "POST" };
    let data = body.to_string();
    write!(socket,"{method} /v1/{path} HTTP/1.1\r\nAuthorization: Bearer {}\r\nx-api-key: hidden-header\r\nContent-Length: {}\r\n\r\n{data}",s.token(),data.len()).unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).unwrap();
    reply
}
fn body(r: &str) -> &str {
    r.split_once("\r\n\r\n").unwrap().1
}
fn req(name: &str) -> V {
    json!({"model":format!("stand-{name}"),"messages":[{"role":"user","content":"hello"}]})
}
#[test]
fn catalogue() {
    let s = server();
    let r = send(&s, "models", V::Null);
    let list: V = serde_json::from_str(body(&r)).unwrap();
    assert_eq!(list["data"].as_array().unwrap().len(), 37);
    assert_ne!(s.token(), server().token());
}
#[test]
fn protocols() {
    let all = load(DEFAULT_DIR).unwrap();
    assert_eq!(all.len(), 37);
    for path in ["messages", "chat/completions", "responses"] {
        for stream in [true, false] {
            let s = server();
            let other = server();
            for (name, script) in &all {
                let mut q = req(name);
                if path == "responses" {
                    q["input"] = q["messages"].take()
                }
                q["stream"] = json!(stream);
                q["tools"] = json!(
                    script
                        .steps
                        .iter()
                        .filter_map(|step| match step {
                            Step::Call { action, .. } => Some(
                                json!({"name":action.strip_prefix("mcp-tool:").unwrap_or(action)})
                            ),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                );
                let mut results = 0;
                loop {
                    let r = send(&s, path, q.clone());
                    assert_eq!(r, send(&other, path, q.clone()), "{name} {path}");
                    assert!(!r.contains("NotApplicable"));
                    let b = body(&r);
                    if name == "stream-cut" {
                        assert_eq!(b.len(), 800);
                        break;
                    }
                    if name == "bad-tool-args" {
                        assert!(b.contains("{broken"));
                        break;
                    }
                    if r.starts_with("HTTP/1.1 200") && stream {
                        assert!(b.contains(match path {
                            "messages" => "message_stop",
                            "responses" if name == "max-tokens" => "response.incomplete",
                            "responses" => "response.completed",
                            _ => "[DONE]",
                        }));
                        for data in b
                            .lines()
                            .filter_map(|l| l.strip_prefix("data: "))
                            .filter(|d| *d != "[DONE]")
                        {
                            serde_json::from_str::<V>(data).unwrap();
                        }
                    } else {
                        serde_json::from_str::<V>(b).unwrap();
                    }
                    if !b.contains("tool_use")
                        && !b.contains("tool_calls")
                        && !b.contains("function_call")
                    {
                        break;
                    }
                    results += 1;
                    assert!(results <= 3);
                    let (field, item) = match path {
                        "messages" => (
                            "messages",
                            json!({"role":"user","content":[{"type":"tool_result","content":"approved"}]}),
                        ),
                        "responses" => (
                            "input",
                            json!({"type":"function_call_output","output":"approved"}),
                        ),
                        _ => ("messages", json!({"role":"tool","content":"approved"})),
                    };
                    q[field].as_array_mut().unwrap().push(item);
                }
                if name == "edit-loop" {
                    assert_eq!(results, 3)
                }
            }
        }
    }
}
#[test]
fn echo_and_priority() {
    let s = server();
    let msg = "  🌎\nß ";
    let mut q = json!({"model":"test","input":msg});
    let r = send(&s, "responses", q.clone());
    let v: V = serde_json::from_str(body(&r)).unwrap();
    assert_eq!(
        v["output"][0]["content"][0]["text"],
        format!(
            "{msg}\nbytes={}\nsha256={:x}",
            msg.len(),
            Sha256::digest(msg)
        )
    );
    q["input"] = json!("[[stand:plain]]");
    q["model"] = json!("stand-auth-fail");
    assert!(send(&s, "responses", q).contains("Stand complete"));
    let log = format!("{:?}", s.transcript());
    assert!(!log.contains(s.token()) && !log.contains("hidden-header"));
}
#[test]
fn tool_mapping() {
    let s = server();
    let mut q = req("ask-user");
    q["tools"] = json!([{"function":{"name":"request_user_input"}}]);
    assert!(send(&s, "chat/completions", q.clone()).contains("request_user_input"));
    q["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"tool","content":"Red"}));
    assert!(send(&s, "chat/completions", q).contains("You chose Red"));
    let mut q = req("permission-approve");
    q["tools"] = json!([]);
    assert!(send(&s, "messages", q).contains("NotApplicable"));
    assert!(s.transcript().last().unwrap().unsupported.is_some());
    assert_eq!(
        resolve("ask-user", &json!({}), "claude").unwrap(),
        "AskUserQuestion"
    );
}
#[test]
fn failures() {
    let s = server();
    for (name, status) in [
        ("rate-limit", 429),
        ("rate-limit", 200),
        ("overloaded", 529),
        ("overloaded", 503),
        ("overloaded", 500),
        ("context-full", 400),
        ("auth-fail", 401),
    ] {
        let r = send(&s, "messages", req(name));
        assert!(r.starts_with(&format!("HTTP/1.1 {status}")));
        if status == 429 {
            assert!(r.contains("Retry-After: 5"))
        }
    }
    for (name, needle) in [
        ("max-tokens", "max_tokens"),
        ("refusal", "refusal"),
        ("stall", "Stand complete"),
    ] {
        assert!(send(&s, "messages", req(name)).contains(needle))
    }
}
#[test]
fn custom_script() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("custom.json"),
        r#"{"slug":"custom","expected":"WF","steps":[{"op":"malformed"}],"seed":0}"#,
    )
    .unwrap();
    let s = Stand::start(d.path(), 0., "pi").unwrap();
    assert!(body(&send(&s, "messages", req("custom"))).contains("data: {\n"));
}
#[test]
fn homes() {
    let fake = tempfile::tempdir().unwrap();
    let p = fake.path().join(".claude");
    std::fs::create_dir(&p).unwrap();
    std::fs::write(p.join("file"), "one").unwrap();
    let before = harness::snapshot(fake.path()).unwrap();
    for cli in vibe_agents::Tier1Agent::ALL {
        let s = harness::Sandbox::new(cli).unwrap();
        let cmd = s.command(std::path::Path::new(cli.slug()));
        assert_eq!(cmd.get_current_dir(), Some(s.path()));
        for (k, v) in cmd.get_envs() {
            if k.to_string_lossy().ends_with("HOME") {
                assert!(std::path::Path::new(v.unwrap()).starts_with(s.path()))
            }
        }
    }
    assert_eq!(before, harness::snapshot(fake.path()).unwrap());
    std::fs::write(p.join("file"), "two").unwrap();
    assert_ne!(before, harness::snapshot(fake.path()).unwrap())
}

#[test]
fn account_exhaustion_never_recovers() {
    use vibe_agents_stand::verify::{account_limit, replay};
    let s = server();
    for path in ["messages", "responses", "chat/completions"] {
        for _ in 0..4 {
            let wire = send(&s, path, req("usage-limit"));
            assert!(wire.starts_with("HTTP/1.1 429"));
            let error: V = serde_json::from_str(body(&wire)).unwrap();
            for (auto, seq, label) in [
                (false, "WF", "usage-limit: лимит аккаунта до"),
                (true, "WI", "продолжит в"),
            ] {
                let (signal, line) = account_limit(&error, auto).unwrap();
                assert_eq!(line, format!("{label} 2030-01-01T00:00:00Z"));
                assert_eq!(
                    replay(vibe_agents::Tier1Agent::Codex, &["start", signal]),
                    seq
                );
            }
        }
        let burst = send(&s, path, req("rate-limit"));
        assert!(account_limit(&serde_json::from_str(body(&burst)).unwrap(), true).is_none());
    }
}

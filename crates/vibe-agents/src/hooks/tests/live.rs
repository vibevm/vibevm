#![deny(unsafe_code)]
use super::*;
use crate::status::store::Store;

#[test]
fn session_paths_survive_turns_and_restart() {
    for provider in [Claude, Codex, Qwen] {
        let mut engine = engine(provider);
        let mut normalizer = normalize::Normalizer::default();
        for payload in [
            json!({"event":"SessionStart","source":"resume","session_id":"root",
                "transcript_path":" /logs/🦀 ","cwd":" /work dir "}),
            json!({"event":"UserPromptSubmit","prompt":"next"}),
            json!({"event":"PreToolUse","agent_id":"child","transcript_path":"wrong","cwd":"wrong"}),
            json!({"event":"Stop","transcript_path":"bad\0path","launch_cwd":"\ninvalid"}),
        ] {
            assert!(normalizer.ingest(&mut engine, event(provider, payload), 1));
        }
        let (_tmp, root) = temp_root();
        let path = root.join("status.json");
        let (mut store, _) = Store::open(&path, 1, |_| true);
        assert!(store.flush(&engine, 1));
        drop(store);
        let (_, restored) = Store::open(&path, 2, |_| true);
        let row = restored.get(&"tab:p".into()).unwrap();
        assert_eq!(row.transcript_path.as_deref(), Some("/logs/🦀"));
        assert_eq!(row.launch_cwd.as_deref(), Some("/work dir"));
    }
}

use crate::state_api::{events::Events, rpc::Caller};
fn subscribe(events: &mut Events) -> String {
    let id = events
        .subscribe("desk", Caller::Owner, &json!({}), |_| json!(null))
        .unwrap();
    assert_eq!(events.next("desk", &id).unwrap().0["type"], "ready");
    id
}

#[test]
fn daemon_stream_is_ordered_and_drops_invalid_hooks() {
    let (_tmp, root) = temp_root();
    let owners = Tier1Agent::ALL.map(|provider| {
        let mut owner = engine(provider).snapshot().rows.remove(0).owner;
        owner.id = format!("tab:{}", provider.slug()).into();
        owner
    });
    let mut service = crate::AgentsService::held(root, owners).unwrap();
    let id = service.with_hook_events(subscribe).unwrap();
    service.open().unwrap();
    let ep = service.endpoint().unwrap();
    let send = |provider: Tier1Agent, payload: serde_json::Value| {
        let mut envelope = event(provider, payload);
        envelope.pane_key = format!("tab:{}", provider.slug());
        let body = serde_json::to_string(&envelope).unwrap();
        assert!(http(ep, "POST", "/v1/hook", &ep.token, &body, body.len()).contains("204"));
    };
    let next = || {
        service
            .with_hook_events(|events| events.next("desk", &id))
            .unwrap()
    };
    for payload in [
        json!({"event":"Stop","session_id":"ses_foreign"}),
        json!({"event":"Stop","session_id":"-bad"}),
        json!({"event":"Unknown"}),
        json!({"event":"PreToolUse","tool_use_id":"toolu_plugin_a"}),
    ] {
        send(Claude, payload);
    }
    assert!(next().is_none());
    for provider in Tier1Agent::ALL {
        let name = match provider {
            OpenCode => "SessionBusy",
            Hermes => "pre_llm_call",
            Pi => "before_agent_start",
            Agy => "PreInvocation",
            _ => "UserPromptSubmit",
        };
        send(
            provider,
            json!({"event":name,"session_id":"root","session_file":"log","platform":"cli","prompt":"abc"}),
        );
    }
    send(
        Claude,
        json!({"event":"PreToolUse","tool_name":"Bash","tool_input":{"command":"password=hidden"}}),
    );
    for (index, provider) in Tier1Agent::ALL.into_iter().enumerate() {
        let (frame, drops) = next().unwrap();
        assert_eq!(drops, 0);
        assert_eq!(frame["type"], "status_mutation");
        assert_eq!(frame["sequence"], index + 1);
        assert_eq!(frame["provider"], provider.slug());
        assert_eq!(frame["state"], "working");
        assert_eq!(frame["lead"]["agentType"], provider.slug());
        assert!(!frame.to_string().contains("\"launch\""));
    }
    let (frame, _) = next().unwrap();
    assert_eq!(frame["lead"]["toolInput"], "[redacted]");
    assert!(!frame.to_string().contains("hidden"));
    assert!(next().is_none());
}

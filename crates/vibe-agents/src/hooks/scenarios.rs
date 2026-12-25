#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#providers");
use super::{normalize::*, *};
use crate::*;
use BaseState::*;
use Tier1Agent::*;
use serde_json::{Value, json};
pub(super) fn event(provider: Tier1Agent, payload: Value) -> Envelope {
    Envelope {
        pane_key: "tab:p".into(),
        tab_id: "tab".into(),
        launch_token: "launch".into(),
        provider,
        payload,
        notify: false,
        is_replay: false,
        agent_process: None,
    }
}
pub(super) fn engine(p: Tier1Agent) -> StatusEngine {
    let mut e = StatusEngine::default();
    assert!(e.register(
        PaneOwner {
            id: "tab:p".into(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "work".into()
            },
            pid: Some(9),
            provider: Some(p),
            session_id: None,
            launch_token: "launch".into(),
            local: true,
            structured: true
        },
        0
    ));
    e
}
struct Fixture(Tier1Agent, StatusEngine, Normalizer);
impl Fixture {
    fn new(p: Tier1Agent) -> Self {
        Self(p, engine(p), Normalizer::default())
    }
    fn row(&self) -> &AgentStatusRecord {
        self.1.get(&"tab:p".into()).unwrap()
    }
    fn send(&mut self, n: &str, mut v: Value) -> bool {
        v["hook_event_name"] = json!(n);
        self.2.ingest(&mut self.1, event(self.0, v), 1)
    }
    fn check(&mut self, n: &str, v: Value, state: BaseState) {
        assert!(self.send(n, v), "{n}");
        assert_eq!(self.row().base_state, state, "{n}")
    }
}
#[test]
fn fences() {
    let mut f = Fixture::new(Claude);
    let mut e = event(Claude, json!({"hook_event_name":"Stop"}));
    e.tab_id = "else".into();
    assert!(!f.2.ingest(&mut f.1, e.clone(), 1));
    e.tab_id.clear();
    e.launch_token = "stale".into();
    assert!(!f.2.ingest(&mut f.1, e.clone(), 1));
    e.launch_token = "launch".into();
    e.agent_process = Some(Identity {
        pid: 11,
        platform: "win32".into(),
        start_time: "2".into(),
    });
    assert!(!f.2.ingest(&mut f.1, e, 1));
    assert_eq!(f.2.take_challenge(), Some(("tab:p".into(), 9, 11)));
    assert!(!f.send("Stop", json!({"session_id":"ses_foreign"})));
    assert!(!f.send("Unknown", json!({})));
    assert_eq!(f.row().source, None)
}
#[test]
fn fields() {
    for s in ["-flag", "\x07bad", "\x7f", "  ", &"a".repeat(513)] {
        assert!(session(s).is_none())
    }
    let v = json!({"command":"ls"});
    assert_eq!(preview("Bash", &v).unwrap(), "ls");
    assert_eq!(preview("__proto__", &v), None);
    assert_eq!(
        preview("Bash", &json!({"command":"export TOKEN=abc"})).unwrap(),
        "[redacted]"
    );
    assert_eq!(message("a\r\n\n\u{2028}b"), "a\n\nb");
    assert_eq!(cap("ab🌐", 3), "ab");
    assert_eq!(
        preview(
            "apply_patch",
            &json!({"command":"*** Begin Patch\n*** Update File: src/a.rs\n*** End Patch"})
        )
        .unwrap(),
        "src/a.rs"
    )
}
#[test]
fn claude() {
    let mut f = Fixture::new(Claude);
    assert!(!f.send("SessionStart", json!({"source":"compact"})));
    f.check(
        "SessionStart",
        json!({"session_id":"s","source":"startup"}),
        Done,
    );
    assert!(f.row().lead.details.session_boundary);
    assert!(!f.send("PreToolUse", json!({"tool_use_id":"toolu_plugin_x"})));
    f.check("UserPromptSubmit", json!({"prompt":"a\r\nb"}), Working);
    f.check("PreToolUse",json!({"tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Target?"},{"question":"Run?"}]}}),Waiting);
    f.check("SubagentStart", json!({"agent_id":"c"}), Waiting);
    assert_eq!(
        f.row().lead.details.tool_input.as_deref(),
        Some("Target?, Run?")
    );
    f.check("SubagentStop", json!({"agent_id":"c"}), Waiting);
    f.check("PostToolUseFailure", json!({"error":"denied"}), Working);
    f.check(
        "StopFailure",
        json!({"error":"bad","last_assistant_message":"limit"}),
        Done,
    );
    assert_eq!(
        f.row().lead.details.last_assistant_message.as_deref(),
        Some("limit")
    );
    assert_eq!(f.row().outcome, Some(TurnOutcome::Failure));
    let plugin = json!({"tool_use_id":"toolu_plugin_x","permission_suggestions":[]});
    f.check("PermissionRequest", plugin.clone(), Waiting);
    assert!(
        f.row()
            .lead
            .details
            .interactive_prompt
            .as_ref()
            .unwrap()
            .contains("disallow_always")
    );
    f.check("PostToolUse", plugin, Done);
    assert!(!f.send("Notification", json!({})));
    f.check("Interrupt", json!({}), Done);
    assert_eq!(f.row().label().ru, "прерван");
    assert!(f.send("SessionEnd", json!({"reason":"logout"})));
    assert!(f.row().ended)
}
#[test]
fn codex_queue() {
    let mut f = Fixture::new(Codex);
    f.check("UserPromptSubmit", json!({"session_id":"root"}), Working);
    for title in ["Port?", "Host?"] {
        let v = json!({"tool_name":"request_user_input_async","tool_use_id":title,"tool_input":{"questions":[{"title":title}]}});
        assert!(f.send("PreToolUse", v.clone()));
        f.check("PostToolUse", v, Waiting)
    }
    f.check("PreToolUse", json!({"tool_name":"exec_command"}), Waiting);
    assert_eq!(f.row().lead.details.tool_input.as_deref(), Some("Port?"));
    let reply = json!({"prompt":"<send_user_message_question_reply>"});
    f.check("UserPromptSubmit", reply.clone(), Waiting);
    assert_eq!(f.row().lead.details.tool_input.as_deref(), Some("Host?"));
    f.check("UserPromptSubmit", reply, Working);
    f.check("Interrupt", json!({}), Done);
    assert_eq!(f.row().outcome, Some(TurnOutcome::Interruption))
}
#[test]
fn notify() {
    let mut f = Fixture::new(Codex);
    f.check("UserPromptSubmit", json!({"session_id":"root"}), Working);
    f.1.record_cancel_intent(&"tab:p".into(), 2);
    for t in ["", "other", "root"] {
        let mut e = event(
            Codex,
            json!({"type":"agent-turn-complete","thread-id":t,"cwd":"same"}),
        );
        e.notify = true;
        assert_eq!(f.2.ingest(&mut f.1, e, 3), t == "root")
    }
    assert_eq!(f.row().source, Some(SignalSource::CorrelatedNotify))
}
#[test]
fn open_code() {
    let mut f = Fixture::new(OpenCode);
    f.check("SessionStart", json!({"sessionID":"s"}), Done);
    f.check("MessagePart", json!({"role":"user","text":"fix"}), Working);
    f.check(
        "PermissionRequest",
        json!({"permission":"bash","metadata":{"command":"rm -rf dist"}}),
        Waiting,
    );
    assert_eq!(
        f.row().lead.details.tool_input.as_deref(),
        Some("rm -rf dist")
    );
    f.check(
        "SessionIdle",
        json!({"root_state":"done","root_turn_error_name":"MessageAbortedError"}),
        Done,
    );
    assert_eq!(f.row().outcome, Some(TurnOutcome::Interruption))
}
#[test]
fn qwen() {
    let mut f = Fixture::new(Qwen);
    f.check("UserPromptSubmit", json!({"session_id":"q"}), Working);
    f.check(
        "PreToolUse",
        json!({"tool_name":"skill","tool_input":{"skill":"review"}}),
        Working,
    );
    assert_eq!(f.row().lead.details.tool_input.as_deref(), Some("review"));
    f.check("PermissionRequest", json!({}), Waiting);
    assert!(!f.send("Notification", json!({})));
    f.check("Cancel", json!({}), Done);
    assert_eq!(f.row().attention_state, AttentionState::Idle)
}
#[test]
fn hermes() {
    let mut f = Fixture::new(Hermes);
    f.check(
        "pre_llm_call",
        json!({"platform":"cli","session_id":"root"}),
        Working,
    );
    assert!(!f.send(
        "pre_llm_call",
        json!({"platform":"subagent","session_id":"child"})
    ));
    assert!(!f.send("post_llm_call", json!({"session_id":"child"})));
    assert!(!f.send("pre_approval_request", json!({"surface":"smart"})));
    f.check("pre_approval_request", json!({"command":"test"}), Waiting);
    f.check("post_approval_response", json!({}), Working);
    f.check("post_llm_call", json!({"assistant_response":"ok"}), Done);
    assert!(!f.send("pre_tool_call", json!({})))
}
#[test]
fn pi() {
    let mut f = Fixture::new(Pi);
    assert!(!f.send("session_start", json!({})));
    f.check(
        "before_agent_start",
        json!({"session_id":"pi","session_file":"log","prompt":"fix"}),
        Working,
    );
    f.check(
        "subagents_update",
        json!({"subagents":[{"id":"child","state":"working"}]}),
        Working,
    );
    assert_eq!(f.row().lead.details.children.len(), 1);
    f.check("ui_prompt_start", json!({}), Waiting);
    f.check("subagents_update", json!({"subagents":[]}), Waiting);
    f.check("ui_prompt_end", json!({"is_idle":true}), Done);
    f.check("model_select", json!({"model":"new"}), Done);
    assert_eq!(f.row().lead.details.model.as_deref(), Some("new"));
    f.check("agent_end", json!({"interrupted":true}), Done)
}
#[test]
fn agy() {
    let mut f = Fixture::new(Agy);
    assert!(!f.send(
        "TuiConversationChanged",
        json!({"conversation_id":"bad","agent_state":"idle"})
    ));
    f.check(
        "TuiConversationChanged",
        json!({"conversation_id":"bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb","agent_state":"idle"}),
        Done,
    );
    let cmd = json!({"step_index":1,"toolCall":{"id":"a","name":"run_command"}});
    let ask = json!({"step_index":2,"toolCall":{"id":"b","name":"ask_question"}});
    f.check("PreToolUse", cmd.clone(), Working);
    f.check("PreToolUse", ask.clone(), Waiting);
    f.check("PostToolUse", cmd, Waiting);
    f.check("PostToolUse", ask, Working);
    f.check(
        "Stop",
        json!({"terminationReason":"ERROR","idle_complete":false}),
        Working,
    );
    f.check(
        "Stop",
        json!({"terminationReason":"ERROR","idle_complete":true,"error":"limit"}),
        Done,
    );
    assert_eq!(f.row().outcome, Some(TurnOutcome::Failure));
    assert!(!f.send("PostToolUse", json!({})))
}

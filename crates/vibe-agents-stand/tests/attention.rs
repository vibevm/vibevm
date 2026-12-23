#![deny(unsafe_code)]
use vibe_agents::*;
use vibe_agents_stand::{DEFAULT_DIR, load};
// Replay normalized observations, not the scenario's expected state string.
fn replay(provider: Tier1Agent, events: &[&str]) -> String {
    let id: AgentId = "test".into();
    let mut engine = StatusEngine::default();
    engine.register(
        PaneOwner {
            id: id.clone(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "scratch".into(),
            },
            provider: Some(provider),
            pid: None,
            session_id: None,
            launch_token: "test".into(),
            structured: false,
            local: true,
        },
        0,
    );
    let mut seen = String::new();
    let mut now = 1;
    for event in events {
        now += 1;
        use BaseState::*;
        use HookEdge::*;
        let input = match *event {
            "start" => Some((TurnStart, Working)),
            "resume" => Some((Update, Working)),
            "permission" => Some((Update, Blocked)),
            "answer" => Some((Update, Waiting)),
            "stop" => Some((Stop, Done)),
            "failure" => Some((StopFailure, Done)),
            "interrupt" => Some((Interrupt, Done)),
            "changed" => {
                engine.mark_changed(&id, now);
                None
            }
            "stale" => {
                now += status::LIVE_MS;
                engine.tick(now);
                None
            }
            "cancel" => {
                engine.record_cancel_intent(&id, now);
                now += 500;
                engine.tick(now);
                None
            }
            "exit" => {
                engine.exit(
                    &id,
                    status::ExitContext {
                        code: Some(0),
                        command_started: true,
                        ..Default::default()
                    },
                    now,
                );
                None
            }
            _ => panic!("unknown observation"),
        };
        if let Some((edge, state)) = input {
            let lead = LeadStatus::new(state);
            assert!(engine.ingest_hook(
                HookInputEvent {
                    id: id.clone(),
                    provider,
                    pid: None,
                    launch_token: "test".into(),
                    session_id: None,
                    continues: None,
                    turn_id: None,
                    edge,
                    lead
                },
                now
            ));
            engine.mark_seen(&id, now);
            if edge == Interrupt {
                assert_eq!(
                    engine.get(&id).unwrap().outcome,
                    Some(TurnOutcome::Interruption)
                )
            }
        }
        use AttentionState as A;
        let ch = match engine.get(&id).unwrap().attention_state {
            A::Working => 'W',
            A::Asking => 'A',
            A::Idle => 'I',
            A::Failed => 'F',
            A::Review => 'R',
            A::Unknown => 'U',
            A::Exited => 'E',
        };
        if !seen.ends_with(ch) {
            seen.push(ch)
        }
    }
    seen
}
#[test]
fn synthetic_attention() {
    for (name, script) in load(DEFAULT_DIR).unwrap() {
        let mut events = vec!["start"];
        let suffix: &[&str] = match name.as_str() {
            "edit-loop" => &["changed", "stop"],
            "ask-user" | "ask-user-multi" => &["answer", "resume", "stop"],
            "permission-approve" | "permission-deny" | "permission-session" | "plan-reject"
            | "sandbox-escalation" => &["permission", "resume", "stop"],
            "plan-approve" => &["permission", "resume", "changed", "stop"],
            "overloaded" | "auth-fail" | "context-full" | "stream-cut" | "bad-tool-args" => {
                &["failure"]
            }
            "interrupt" => &["interrupt"],
            "interrupt-in-prompt" => &["permission", "interrupt"],
            "stall" => &["stale"],
            "exit" => &["exit"],
            _ => &["stop"],
        };
        events.extend_from_slice(suffix);
        for cli in Tier1Agent::ALL {
            assert_eq!(replay(cli, &events), script.expected, "{name}")
        }
    }
}
#[test]
fn disputed_cancel() {
    assert_eq!(
        replay(
            Tier1Agent::Qwen,
            &["start", "permission", "cancel", "interrupt"]
        ),
        "WAUF"
    )
}
// Optional input: normalized evidence only, never raw provider output.
#[test]
fn observed() {
    let Some(path) = std::env::var_os("STAND_OBSERVATIONS") else {
        return;
    };
    let rows = std::fs::read_to_string(path).unwrap();
    for line in rows.lines() {
        let mut fields = line.split_whitespace();
        let label = fields.next().unwrap();
        let provider = Tier1Agent::from_app(fields.next().unwrap()).unwrap();
        let events: Vec<_> = fields.collect();
        println!("OBS {label} {}", replay(provider, &events))
    }
}

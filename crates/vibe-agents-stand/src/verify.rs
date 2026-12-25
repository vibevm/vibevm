#![deny(unsafe_code)]
use vibe_agents::*;
// Replay normalized observations, not the scenario's expected state string.
pub fn replay(provider: Tier1Agent, events: &[&str]) -> String {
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

#[derive(Clone, Copy)]
pub struct Limits {
    pub stall_threshold_ms: u64,
    pub run_deadline_ms: u64,
}
impl Limits {
    /// Advance virtual time only for a silent stream; a retrying server is not silent.
    pub fn tick(self, elapsed_ms: u64, silent_ms: u64) -> Option<&'static str> {
        if elapsed_ms >= self.run_deadline_ms {
            Some("failure")
        } else if silent_ms >= self.stall_threshold_ms {
            Some("stale")
        } else {
            None
        }
    }
}

pub fn verify(
    script: &crate::Scenario,
    events: &[&str],
    seq: &str,
    interactive: bool,
) -> (bool, &'static str) {
    let error = events.contains(&"failure");
    let normal = events.contains(&"stop");
    match script.slug.as_str() {
        "refusal" | "max-tokens" | "bad-tool-args" if error => (
            seq == "WF",
            match script.slug.as_str() {
                "refusal" => "refusal: отказ модели",
                "max-tokens" => "output-limit: упёрся в лимит ответа",
                _ => "error",
            },
        ),
        "refusal" | "max-tokens" | "bad-tool-args" => (normal && seq == "WI", ""),
        "exit" => (seq == "WIE" || interactive && seq == "WE", ""),
        "interrupt" | "interrupt-in-prompt" => {
            if events.contains(&"interrupt") {
                (
                    seq.replace("UF", "F") == script.expected,
                    "interruption: прерван",
                )
            } else {
                (!interactive && seq.ends_with('U'), "unconfirmed")
            }
        }
        _ => (seq == script.expected, ""),
    }
}

/// A reset is scheduled only by an opted-in caller. A transient 429 has no reset.
pub fn account_limit(
    error: &serde_json::Value,
    auto_continue: bool,
) -> Option<(&'static str, String)> {
    let e = &error["error"];
    if e["code"] != "usage_limit_reached" {
        return None;
    }
    let reset = e["message"].as_str()?.split_once(" until ")?.1;
    if reset.is_empty() {
        return None;
    }
    Some(if auto_continue {
        ("stop", format!("продолжит в {reset}"))
    } else {
        ("failure", format!("usage-limit: лимит аккаунта до {reset}"))
    })
}

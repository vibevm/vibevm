#![deny(unsafe_code)]
use super::*;
use crate::commands::agents::runtime::request;
use serde_json::{Value, json};
use std::io::{self, Write};
use vibe_agents::attention::Target;

#[derive(Default)]
pub(super) struct Consumer {
    focus: Option<AgentId>,
    sequence: Option<u64>,
}

impl Consumer {
    fn consume(&mut self, batch: &Value, mut out: impl Write) -> io::Result<bool> {
        let mut refresh = batch["dropped"].as_u64().unwrap_or_default() > 0;
        for frame in batch["frames"].as_array().into_iter().flatten() {
            match frame["type"].as_str() {
                Some("ready") => self.sequence = None,
                Some("status_mutation") => {
                    self.sequence = frame["sequence"].as_u64();
                    refresh = true;
                }
                Some("pty_attention") => {
                    if frame["bell"] == "\x07" {
                        out.write_all(b"\x07")?;
                    }
                    if let Some(osc) = frame["osc"].as_str()
                        && let Some(body) = osc
                            .strip_prefix("\x1b]9;")
                            .or_else(|| osc.strip_prefix("\x1b]777;notify;"))
                            .and_then(|s| s.strip_suffix("\x1b\\"))
                        && !body.chars().any(char::is_control)
                    {
                        out.write_all(osc.as_bytes())?;
                    }
                }
                _ => {}
            }
        }
        out.flush()?;
        Ok(refresh)
    }
}

impl Roster {
    fn online(&self) -> bool {
        #[cfg(test)]
        if self.fixture || std::env::var_os("VIBE_AGENTS_STATE_DIR").is_none() {
            return false;
        }
        state_dir().is_ok_and(|dir| dir.join("runtime/runtime.json").is_file())
    }
    pub(super) fn poll_stream(&mut self) {
        if self.online()
            && let Ok(batch) = request("events.poll", json!({}))
        {
            // Mutations omit owner data; reload the authoritative projection below.
            if self
                .stream
                .consume(&batch, io::stdout().lock())
                .unwrap_or(true)
            {
                self.last = None;
            }
        }
    }
    pub(super) fn observe_focus(&mut self) {
        let current = self
            .pult
            .stage
            .layout
            .current()
            .map(|m| AgentId(m.key().id.clone()));
        if current != self.stream.focus {
            if let Some(id) = current {
                self.acknowledge_focus(&id);
            } else {
                self.stream.focus = None;
            }
        }
    }
    pub(super) fn acknowledge_focus(&mut self, id: &AgentId) {
        self.stream.focus = Some(id.clone());
        if self.online()
            && let Ok(last) = request("attention.last_notified", json!({}))
            && let Some(target) = self.live_target(&last["notification"]["target"])
            && target == *id
        {
            let _ = request("attention.acknowledge", last);
        }
    }
    fn live_target(&self, value: &Value) -> Option<AgentId> {
        let target: Target = serde_json::from_value(value.clone()).ok()?;
        self.snapshot
            .rows
            .iter()
            .any(|r| !r.ended && Target::from(r) == target)
            .then_some(target.agent_id)
    }
    pub(super) fn take_waiting_target(&mut self) -> Option<AgentId> {
        if !self.online() {
            return None;
        }
        let reply = request(
            "attention.take_waiting_target",
            json!({"scope":self.scope()}),
        )
        .ok()?;
        if reply["target"].is_null() {
            return None;
        }
        self.last = None;
        self.refresh();
        self.live_target(&reply["target"])
    }
}

#[test]
fn consume_service_mutation_and_terminal_effect_once() {
    use vibe_agents::{
        AgentsService, BaseState, HookEdge, HookInputEvent, LeadStatus, PaneOwner, WorkspaceRef,
    };
    let tmp = tempfile::tempdir().unwrap();
    let service = AgentsService::held(
        tmp.path().into(),
        [PaneOwner {
            id: "a".into(),
            workspace: WorkspaceRef {
                host: "h".into(),
                worktree_id: "w".into(),
            },
            provider: Some(Tier1Agent::Pi),
            pid: None,
            session_id: None,
            launch_token: "private".into(),
            structured: true,
            local: true,
        }],
    )
    .unwrap();
    assert!(
        service
            .update(|engine, now| engine.ingest_hook(
                HookInputEvent {
                    id: "a".into(),
                    provider: Tier1Agent::Pi,
                    pid: None,
                    launch_token: "private".into(),
                    session_id: None,
                    continues: None,
                    turn_id: Some("t".into()),
                    edge: HookEdge::TurnStart,
                    lead: LeadStatus::new(BaseState::Working),
                },
                now
            ))
            .unwrap()
    );
    service
        .with_hook_events(|events| {
            events.emit(&json!({"type":"pty_attention","bell":"\x07","osc":"\x1b]9;ready\x1b\\"}))
        })
        .unwrap();
    let mut c = Consumer::default();
    let mut out = Vec::new();
    assert!(
        c.consume(&service.poll_events().unwrap(), &mut out)
            .unwrap()
    );
    assert!(c.sequence.is_some());
    assert!(
        !c.consume(&service.poll_events().unwrap(), &mut out)
            .unwrap()
    );
    assert_eq!(out, b"\x07\x1b]9;ready\x1b\\");
}

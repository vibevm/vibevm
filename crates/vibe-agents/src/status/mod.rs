#![deny(unsafe_code)]
//! Drive with a single local monotonic clock. Tick even when no bytes arrive.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#signals");
mod fold;
mod reconcile;
pub use reconcile::ExitContext;
pub mod store;
use crate::*;
use BaseState::*;
use HookEdge::*;
use SignalSource::*;
pub use fold::{derive_attention, fold};
use std::collections::BTreeMap;
pub const LIVE_MS: u64 = 1_800_000;
#[derive(Clone, Debug)]
pub struct Observation {
    pub lead: LeadStatus,
    pub facet: ProgramStatus,
    pub child_hold_lapsed: bool,
}
struct Slot {
    revision: Option<u64>,
    row: AgentStatusRecord,
    hook: Option<(HookInputEvent, u64)>,
    program: Option<Observation>,
    cancel: Option<u64>,
    pending: Option<(Transition, u64)>,
    hidden: bool,
}
impl Slot {
    fn new(row: AgentStatusRecord) -> Self {
        Self {
            revision: None,
            row,
            hook: None,
            program: None,
            cancel: None,
            pending: None,
            hidden: false,
        }
    }
    fn confirm(&mut self) {
        self.cancel = None;
        self.row.quarantine = None;
        self.row.restored_unconfirmed = false
    }
    fn new_turn(&mut self) {
        self.row.checked = false;
        self.row.unseen = true;
        self.row.changed_files = false;
        self.pending = None
    }
    fn select(&mut self, lead: LeadStatus, source: SignalSource, now: u64) {
        let r = &mut self.row;
        (r.base_state, r.ask_kind, r.working_mode) = fold(&lead);
        r.outcome = lead.details.outcome;
        r.changed_files |= lead.details.changed_files;
        r.lead = lead;
        r.source = Some(source);
        r.confidence = if source == ManagedHook || source == ProcessExit {
            Confidence::High
        } else {
            Confidence::Medium
        };
        r.received_ms = now;
    }
}
pub struct StatusEngine {
    slots: BTreeMap<AgentId, Slot>,
    events: Vec<StatusEvent>,
    stream: crate::state_api::events::Events,
    pub cancel_debounce_ms: u64,
}
impl Default for StatusEngine {
    fn default() -> Self {
        Self {
            slots: BTreeMap::new(),
            events: vec![],
            stream: Default::default(),
            cancel_debounce_ms: 500,
        }
    }
}
impl StatusEngine {
    /// Hook stream is independent of the attention router's semantic event drain.
    pub fn hook_events(&mut self) -> &mut crate::state_api::events::Events {
        &mut self.stream
    }
    pub fn snapshot(&self) -> StatusSnapshot {
        StatusSnapshot {
            rows: self
                .slots
                .values()
                .filter(|s| !s.hidden)
                .map(|s| s.row.clone())
                .collect(),
        }
    }
    pub fn get(&self, id: &AgentId) -> Option<&AgentStatusRecord> {
        self.slots.get(id).map(|s| &s.row)
    }
    /// Drain once and fan out to snapshot subscribers in order.
    pub fn drain_events(&mut self) -> Vec<StatusEvent> {
        std::mem::take(&mut self.events)
    }
    pub fn register(&mut self, owner: PaneOwner, now: u64) -> bool {
        if owner.launch_token.is_empty()
            || self
                .get(&owner.id)
                .is_some_and(|r| !r.ended || r.owner.launch_token == owner.launch_token)
        {
            return false;
        }
        let row = AgentStatusRecord {
            owner,
            transcript_path: None,
            launch_cwd: None,
            turn_id: None,
            lead: LeadStatus::new(Done),
            base_state: Done,
            ask_kind: None,
            working_mode: None,
            outcome: None,
            attention_state: AttentionState::Unknown,
            unseen: true,
            checked: false,
            changed_files: false,
            ended: false,
            resume_kept: true,
            resume_retired: None,
            restored_unconfirmed: false,
            fresh: false,
            quarantine: None,
            source: None,
            confidence: Confidence::Low,
            program_status: None,
            child_hold_lapsed: false,
            received_ms: now,
            state_started_ms: now,
        };
        self.events.push(StatusEvent::Upsert(Box::new(row.clone())));
        self.slots.insert(row.owner.id.clone(), Slot::new(row));
        true
    }
    pub fn ingest_hook(&mut self, e: HookInputEvent, now: u64) -> bool {
        self.ingest_with_paths(e, now, None, None)
    }
    pub(crate) fn ingest_with_paths(
        &mut self,
        mut e: HookInputEvent,
        now: u64,
        transcript_path: Option<String>,
        launch_cwd: Option<String>,
    ) -> bool {
        let id = e.id.clone();
        let Some(s) = self.slots.get_mut(&id) else {
            return false;
        };
        let old = s.row.clone();
        let o = &old.owner;
        if old.ended
            || o.launch_token != e.launch_token
            || o.provider.is_some_and(|p| p != e.provider)
            || o.pid.is_some() && o.pid != e.pid
        {
            return false;
        }
        if o.session_id.is_some()
            && e.session_id != o.session_id
            && (e.session_id.is_none()
                || matches!(e.provider, Tier1Agent::Agy | Tier1Agent::Hermes)
                || if o.pid.is_none() {
                    e.continues != o.session_id
                } else {
                    e.provider != Tier1Agent::Claude
                })
        {
            return false;
        }
        if !matches!(e.edge, TurnStart | SessionStart)
            && old.turn_id.is_some()
            && e.turn_id.is_some()
            && e.turn_id != old.turn_id
        {
            return false;
        }
        if e.edge == ToolEnd
            && (old.base_state == Done
                || old.lead.details.tool_use_id.is_some()
                    && old.lead.details.tool_use_id != e.lead.details.tool_use_id)
        {
            return false;
        }
        if old.base_state == Done
            && old.outcome.is_some()
            && e.edge == Update
            && e.lead.state != Done
            && e.turn_id.is_some()
            && old.turn_id == e.turn_id
        {
            return false;
        }
        // Paths belong to the root session, not a particular turn or signal source.
        if o.session_id.is_some() && o.session_id != e.session_id {
            s.row.transcript_path = None;
            s.row.launch_cwd = None;
        }
        if transcript_path.is_some() {
            s.row.transcript_path = transcript_path;
        }
        if launch_cwd.is_some() && (e.edge == SessionStart || s.row.launch_cwd.is_none()) {
            s.row.launch_cwd = launch_cwd;
        }
        s.row.owner.session_id = e.session_id.clone();
        if s.row.owner.pid.is_none() {
            s.row.owner.pid = e.pid;
        }
        s.row.owner.provider = Some(e.provider);
        if matches!(e.edge, Quit | SessionEnd) {
            let accepted = self.exit(
                &id,
                ExitContext {
                    code: Some(0),
                    explicit_quit: e.edge == Quit,
                    ..Default::default()
                },
                now,
            );
            if accepted {
                self.stream.emit_status(&self.slots[&id].row);
            }
            return accepted;
        }
        if e.edge == TurnStart
            && (e.turn_id.is_none() || e.turn_id != old.turn_id || old.base_state == Done)
        {
            s.new_turn();
            s.row.turn_id = e.turn_id.clone();
            self.events.push(StatusEvent::Transition(
                id.clone(),
                Transition::PromptSubmitted,
            ))
        }
        if e.turn_id.is_some() {
            s.row.turn_id = e.turn_id.clone()
        }
        let d = &mut e.lead.details;
        match e.edge {
            SessionStart | Cancel | Supersede => {
                e.lead.state = Done;
                d.session_boundary = true;
                d.outcome = None
            }
            Stop | StopFailure | Interrupt => {
                e.lead.state = Done;
                d.outcome = Some(match e.edge {
                    Interrupt => TurnOutcome::Interruption,
                    StopFailure => TurnOutcome::Failure,
                    _ => d.outcome.unwrap_or(TurnOutcome::Success),
                })
            }
            ToolEnd => {
                e.lead.state = Working;
                d.tool_use_id = None
            }
            _ => (),
        }
        e.lead.normalize();
        s.confirm();
        s.select(e.lead.clone(), ManagedHook, now);
        s.hook = Some((e, now));
        s.reconcile(now);
        self.publish(old, now);
        self.stream.emit_status(&self.slots[&id].row);
        true
    }
    /// Caller binds terminal stream to the launch token, not just the pane key.
    pub fn ingest_osc(
        &mut self,
        id: &AgentId,
        token: &str,
        mut obs: Observation,
        now: u64,
    ) -> bool {
        let Some(s) = self.slots.get_mut(id) else {
            return false;
        };
        let old = s.row.clone();
        if old.ended || old.owner.launch_token != token {
            return false;
        }
        obs.lead.normalize();
        let cancel = s.cancel.is_some();
        if s.cancel
            .is_some_and(|intent| obs.facet.observed_at_ms < intent)
        {
            return false;
        }
        if cancel {
            s.hook = None;
        }
        s.confirm();
        let state = obs.facet.state;
        if cancel && matches!(state, ProgramState::Done | ProgramState::Idle) {
            obs.lead = LeadStatus::new(Done);
            obs.lead.details.session_boundary = true;
            s.row.unseen = false
        } else if state == ProgramState::Idle
            && old.unseen
            && old.outcome.is_some()
            && old.base_state == Done
        {
            obs.lead = old.lead.clone()
        } else if state == ProgramState::Idle
            && (old.owner.provider == Some(Tier1Agent::OpenCode)
                || obs.lead.details.agent_type.as_deref() == Some("opencode"))
            && old.base_state == Working
        {
            obs.lead.details.session_boundary = false;
            obs.lead.details.outcome = Some(TurnOutcome::Success)
        }
        s.row.program_status = Some(obs.facet.clone());
        s.row.child_hold_lapsed = obs.child_hold_lapsed;
        s.program = Some(obs);
        if cancel || s.hook.is_none() || s.row.source == Some(Osc7501) {
            s.choose_program(
                if s.program.as_ref().is_some_and(|p| p.lead.state != Done) {
                    s.row.program_status.as_ref().unwrap().observed_at_ms
                } else {
                    now
                },
            )
        } else {
            s.reconcile(now)
        }
        if s.row.source == Some(Osc7501)
            && old.base_state == Done
            && !s.row.lead.details.session_boundary
            && (s.row.base_state != Done || old.outcome.is_none())
        {
            s.new_turn()
        }
        self.publish(old, now);
        true
    }
    pub fn clear_osc(&mut self, id: &AgentId, token: &str, now: u64) {
        if let Some(s) = self.slots.get_mut(id)
            && !s.row.ended
            && s.row.owner.launch_token == token
        {
            let old = s.row.clone();
            s.program = None;
            s.row.program_status = None;
            s.row.child_hold_lapsed = false;
            if let Some((e, t)) = &s.hook {
                s.select(e.lead.clone(), ManagedHook, *t)
            } else if old.source == Some(Osc7501) {
                s.row.source = None;
                s.row.confidence = Confidence::Low
            }
            self.publish(old, now)
        }
    }
    pub fn hint(&mut self, id: &AgentId, source: SignalSource) {
        if matches!(source, ScreenHint | Osc9Hint | ProcessActivity)
            && self.get(id).is_some_and(|r| !r.ended)
        {
            self.events
                .push(StatusEvent::Hint(id.clone(), source, Confidence::Low))
        }
    }
    pub fn notify(
        &mut self,
        id: &AgentId,
        event: &str,
        thread: Option<&SessionId>,
        now: u64,
    ) -> bool {
        let Some(s) = self.slots.get_mut(id) else {
            return false;
        };
        let old = s.row.clone();
        if old.ended {
            return false;
        }
        if event != "agent-turn-complete"
            || old.owner.provider != Some(Tier1Agent::Codex)
            || thread.is_none()
            || thread != old.owner.session_id.as_ref()
        {
            self.hint(id, Osc9Hint);
            return false;
        }
        if s.cancel.is_none() && old.fresh && matches!(old.source, Some(ManagedHook | Osc7501)) {
            return false;
        }
        s.confirm();
        s.hook = None;
        let mut lead = LeadStatus::new(Done);
        lead.details.outcome = Some(TurnOutcome::Success);
        s.select(lead, CorrelatedNotify, now);
        self.publish(old, now);
        self.stream.emit_status(&self.slots[id].row);
        true
    }
    pub fn record_cancel_intent(&mut self, id: &AgentId, now: u64) {
        if let Some(s) = self.slots.get_mut(id)
            && !s.row.ended
            && s.row.base_state != Done
        {
            s.cancel.get_or_insert(now);
        }
    }
    pub fn mark_seen(&mut self, id: &AgentId, now: u64) {
        self.edit_review(id, now, |r| r.unseen = false)
    }
    pub fn mark_checked(&mut self, id: &AgentId, now: u64) {
        self.edit_review(id, now, |r| {
            r.unseen = false;
            r.checked = true
        })
    }
    pub fn mark_changed(&mut self, id: &AgentId, now: u64) {
        self.edit_review(id, now, |r| r.changed_files = true)
    }
    fn edit_review(&mut self, id: &AgentId, now: u64, f: impl FnOnce(&mut AgentStatusRecord)) {
        if let Some(s) = self.slots.get_mut(id)
            && !s.hidden
        {
            let old = s.row.clone();
            f(&mut s.row);
            self.publish(old, now)
        }
    }
}

#[cfg(test)]
mod tests;

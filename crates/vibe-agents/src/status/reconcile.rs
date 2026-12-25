#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#signals");
use super::*;
impl Slot {
    pub(super) fn choose_program(&mut self, now: u64) {
        if let Some(p) = &self.program {
            self.select(p.lead.clone(), Osc7501, now)
        }
    }
    pub(super) fn reconcile(&mut self, now: u64) {
        let (Some((h, t)), Some(p)) = (&self.hook, &self.program) else {
            return;
        };
        if self.row.source != Some(ManagedHook) || self.cancel.is_some() {
            return;
        }
        let (base, _, mode) = fold(&h.lead);
        let target = fold(&p.lead).0;
        let newer = p.facet.observed_at_ms > *t;
        if now.saturating_sub(p.facet.observed_at_ms) >= LIVE_MS && target != Done {
            return;
        }
        let elapsed = now.saturating_sub(*t);
        let adopt = match h.provider {
            Tier1Agent::Claude
                if h.lead.details.session_boundary && p.facet.state == ProgramState::Blocked =>
            {
                true
            }
            _ if !newer => false,
            Tier1Agent::OpenCode if target != Done => false,
            Tier1Agent::Pi
                if p.child_hold_lapsed
                    && h.lead.details.children.iter().any(|c| c.state != Done) =>
            {
                false
            }
            Tier1Agent::Agy if base == Working && target == Waiting => true,
            Tier1Agent::Agy if base == Working && target == Done && h.lead.state == Done => {
                elapsed
                    >= if mode == Some(WorkingMode::Monitoring) {
                        LIVE_MS
                    } else {
                        2000
                    }
            }
            _ => base != target && elapsed >= 120_000,
        };
        if adopt {
            self.choose_program(p.facet.observed_at_ms)
        }
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct ExitContext {
    pub code: Option<i32>,
    pub explicit_quit: bool,
    pub command_started: bool,
    pub shutdown: bool,
    pub os_session_end: bool,
    pub query_end_ms: Option<u64>,
    pub user_input_after_query: bool,
}
impl StatusEngine {
    pub fn tick(&mut self, now: u64) {
        for id in self.slots.keys().cloned().collect::<Vec<_>>() {
            let s = self.slots.get_mut(&id).unwrap();
            if s.row.ended {
                continue;
            }
            let old = s.row.clone();
            if let Some(t) = s.cancel
                && now.saturating_sub(t) >= self.cancel_debounce_ms
                && s.row.quarantine.is_none()
            {
                s.row.quarantine = Some(QuarantineRecord {
                    intent_ms: t,
                    disputed: old.base_state,
                    hook: s.hook.as_ref().map(|(h, _)| h.clone()),
                })
            }
            s.reconcile(now);
            if s.row
                .program_status
                .as_ref()
                .is_some_and(|p| now.saturating_sub(p.observed_at_ms) >= LIVE_MS)
            {
                s.row.program_status = None;
                s.program = None
            }
            self.publish(old, now)
        }
    }
    pub fn exit(&mut self, id: &AgentId, ctx: ExitContext, now: u64) -> bool {
        let Some(s) = self.slots.get_mut(id) else {
            return false;
        };
        if s.row.ended {
            return false;
        }
        let old = s.row.clone();
        let shutting = ctx.shutdown
            || ctx.os_session_end
            || !ctx.user_input_after_query
                && ctx
                    .query_end_ms
                    .is_some_and(|t| now.saturating_sub(t) < 15000);
        let retire = ctx.explicit_quit
            || ctx.command_started && !shutting && matches!(ctx.code, Some(0 | 130));
        let mut lead = LeadStatus::new(Done);
        if !retire && ctx.code != Some(0) {
            lead.details.outcome = Some(TurnOutcome::Failure)
        }
        s.confirm();
        s.select(lead, ProcessExit, now);
        s.pending = None;
        s.program = None;
        s.hook = None;
        s.row.program_status = None;
        s.row.ended = true;
        s.row.resume_kept = !retire;
        s.row.resume_retired = retire.then_some(true);
        self.publish(old, now);
        true
    }
    pub(super) fn publish(&mut self, mut old: AgentStatusRecord, now: u64) {
        let id = old.owner.id.clone();
        let slot = self.slots.get_mut(&id).unwrap();
        let r = &mut slot.row;
        r.fresh = r.source.is_some()
            && !r.restored_unconfirmed
            && (r.base_state == Done
                || r.owner.structured
                || now.saturating_sub(r.received_ms) < LIVE_MS);
        r.attention_state = derive_attention(r);
        let auth = |r: &AgentStatusRecord| {
            r.source == Some(Osc7501)
                && r.program_status
                    .as_ref()
                    .is_some_and(|p| p.kind == Some(ProgramKind::Auth))
        };
        if old.base_state != r.base_state
            || old.attention_state != r.attention_state
            || old.ask_kind != r.ask_kind
            || old.outcome != r.outcome
            || auth(&old) != auth(r)
            || old.turn_id != r.turn_id
        {
            r.state_started_ms = now;
            slot.pending = match r.attention_state {
                AttentionState::Asking => Some((
                    Transition::NeedsInput,
                    now.saturating_add(if auth(r) { 3000 } else { 0 }),
                )),
                AttentionState::Failed => Some((Transition::Errored, now)),
                AttentionState::Review | AttentionState::Idle
                    if old.base_state != Done || old.outcome != r.outcome =>
                {
                    if slot
                        .hook
                        .as_ref()
                        .is_some_and(|(h, _)| matches!(h.edge, Cancel | Supersede))
                        && r.source == Some(ManagedHook)
                    {
                        Some((Transition::Rest, now))
                    } else if r.lead.details.session_boundary {
                        None
                    } else {
                        Some((Transition::TurnFinished, now.saturating_add(1500)))
                    }
                }
                AttentionState::Review | AttentionState::Idle => slot.pending,
                _ => None,
            };
        }
        old.received_ms = r.received_ms;
        if let (Some(a), Some(b)) = (&mut old.program_status, &r.program_status) {
            a.observed_at_ms = b.observed_at_ms
        }
        if old != *r {
            self.events.push(StatusEvent::Upsert(Box::new(r.clone())))
        }
        if let Some((kind, deadline)) = slot.pending
            && now >= deadline
        {
            self.events.push(StatusEvent::Transition(id, kind));
            slot.pending = None
        }
    }
}

#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A02-osc7501-and-rules#wire"
);
use super::*;
use crate::status::{LIVE_MS, Observation};
use ProgramState::*;
use std::collections::VecDeque;
#[derive(Default)]
pub struct Records(VecDeque<(Report, u64)>);
impl Records {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get(&self, id: Option<&str>) -> Option<&Report> {
        self.0
            .iter()
            .find(|(r, _)| r.id.as_deref() == id)
            .map(|p| &p.0)
    }
    /// Apply in byte order. Query/answer observations never change a row.
    pub fn apply(
        &mut self,
        frame: Frame,
        now: u64,
        engine: &mut StatusEngine,
        id: &AgentId,
        token: &str,
    ) {
        match frame {
            Frame::Query | Frame::Capabilities => return,
            Frame::Reset => self.0.clear(),
            Frame::Prompt => self.0.retain(|(r, _)| matches!(r.state, Done | Error)),
            Frame::Report(mut r) => {
                if r.state == Clear {
                    if let Some(path) = r.id {
                        self.0.retain(|(c, _)| {
                            !c.id.as_ref().is_some_and(|p| {
                                p == &path
                                    || p.strip_prefix(&path).is_some_and(|s| s.starts_with('/'))
                            })
                        })
                    } else {
                        self.0.clear()
                    }
                } else {
                    if r.app.is_none() {
                        let mut key = r.id.as_deref();
                        while let Some(path) = key {
                            key = path.rsplit_once('/').map(|(p, _)| p);
                            if let Some(app) = self.get(key).and_then(|p| p.app.clone()) {
                                r.app = Some(app);
                                break;
                            }
                        }
                        if r.id.is_none() {
                            r.app = self.get(None).and_then(|p| p.app.clone())
                        }
                    }
                    self.0.retain(|(c, _)| c.id != r.id);
                    self.0.push_back((r, now));
                    if self.len() > 256 {
                        self.0.pop_front();
                    }
                }
            }
        }
        self.publish(now, false, engine, id, token)
    }
    pub fn tick(&mut self, now: u64, engine: &mut StatusEngine, id: &AgentId, token: &str) {
        let n = self.len();
        self.0
            .retain(|(r, t)| r.id.is_none() || now.saturating_sub(*t) < LIVE_MS);
        if n != self.len() {
            self.publish(now, true, engine, id, token)
        }
    }
    fn publish(
        &self,
        now: u64,
        lapsed: bool,
        engine: &mut StatusEngine,
        id: &AgentId,
        token: &str,
    ) {
        let Some((root, t)) = self.0.iter().find(|(r, _)| r.id.is_none()) else {
            engine.clear_osc(id, token, now);
            return;
        };
        let mut lead = root.lead();
        if lead.details.agent_type.as_deref() != Some("opencode") {
            for (r, _) in &self.0 {
                if let Some(path) = &r.id {
                    let c = r.lead();
                    if c.state != BaseState::Done {
                        lead.details.children.push(ChildStatus {
                            id: path.clone(),
                            agent_type: c.details.agent_type,
                            kind: ChildKind::Agent,
                            residency: None,
                            state: c.state,
                            ask_kind: c.details.ask_kind,
                            monitoring: false,
                        })
                    }
                }
            }
        }
        let facet = ProgramStatus {
            state: root.state,
            kind: root.kind,
            progress: root.progress,
            message: root.msg.clone(),
            title: root.title.clone(),
            observed_at_ms: *t,
        };
        let child_hold_lapsed =
            lapsed && lead.state == BaseState::Done && lead.details.children.is_empty();
        engine.ingest_osc(
            id,
            token,
            Observation {
                lead,
                facet,
                child_hold_lapsed,
            },
            now,
        );
    }
}
impl Report {
    pub fn lead(&self) -> LeadStatus {
        let mut l = LeadStatus::new(match self.state {
            Working => BaseState::Working,
            Blocked
                if matches!(
                    self.kind,
                    Some(ProgramKind::Permission | ProgramKind::Question)
                ) =>
            {
                BaseState::Waiting
            }
            Blocked => BaseState::Blocked,
            _ => BaseState::Done,
        });
        l.details.agent_type = self
            .app
            .as_deref()
            .map(|s| Tier1Agent::from_app(s).map_or(s, |a| a.slug()).to_owned());
        if self.state == Blocked {
            l.details.ask_kind = Some(match self.kind {
                Some(ProgramKind::Question) => AskKind::Question,
                Some(ProgramKind::Permission) => AskKind::Permission,
                _ => AskKind::Input,
            })
        }
        l.details.outcome = match self.state {
            Error => Some(TurnOutcome::Failure),
            Done => Some(TurnOutcome::Success),
            _ => None,
        };
        l.details.session_boundary = self.state == Idle;
        l
    }
}
#[derive(Default, Debug)]
pub struct Presentation {
    pub progress: Option<u8>,
    pub message: Option<String>,
    pub banner: Option<String>,
}
impl AgentStatusRecord {
    pub fn presentation(&self, now: u64) -> Presentation {
        let mut result = Presentation::default();
        let Some(p) = &self.program_status else {
            return result;
        };
        if !self.fresh
            || self.ended
            || self.quarantine.is_some()
            || now.saturating_sub(p.observed_at_ms) >= LIVE_MS
        {
            return result;
        }
        let msg = p.message.as_ref().map(|s| display_text(s, 400));
        if self.base_state != BaseState::Done {
            result.progress = p.progress;
            if self.lead.details.tool_name.is_none() {
                result.message = msg.clone()
            }
        }
        if p.state == Blocked
            && (self.base_state == BaseState::Working
                || self.base_state == BaseState::Done
                    && matches!(p.kind, None | Some(ProgramKind::Auth)))
        {
            let title = match p.kind {
                Some(ProgramKind::Auth) => "Sign-in required",
                Some(ProgramKind::Question) => "Needs an answer",
                Some(ProgramKind::Permission) => "Needs approval",
                None => "Needs you",
            };
            result.banner = Some(msg.map_or_else(|| title.into(), |s| format!("{title}: {s}")))
        }
        result
    }
}

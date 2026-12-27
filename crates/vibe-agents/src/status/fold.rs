#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#attention"
);
use crate::*;
use BaseState::*;
/// Fold visible children without losing the lead verdict.
pub fn fold(lead: &LeadStatus) -> (BaseState, Option<AskKind>, Option<WorkingMode>) {
    let d = &lead.details;
    if matches!(lead.state, Waiting | Blocked) {
        return (lead.state, d.ask_kind, None);
    }
    if let Some(c) = d
        .children
        .iter()
        .find(|c| matches!(c.state, Waiting | Blocked))
    {
        return (Waiting, c.ask_kind, None);
    }
    if lead.state == Working {
        let background = !d.background_commands.is_empty()
            || d.children
                .iter()
                .any(|c| c.state == Working && c.residency == Some(Residency::Background));
        return (
            Working,
            None,
            if background {
                Some(WorkingMode::Background)
            } else {
                d.working_mode
            },
        );
    }
    let mut mode = None;
    for c in d.children.iter().filter(|c| c.state == Working) {
        if !c.monitoring && c.kind != ChildKind::Monitor {
            return (Working, None, Some(WorkingMode::Background));
        }
        mode = Some(WorkingMode::Monitoring)
    }
    (if mode.is_some() { Working } else { Done }, None, mode)
}
/// Sole attention projection for every client.
pub fn derive_attention(r: &AgentStatusRecord) -> AttentionState {
    use AttentionState as A;
    if r.ended {
        return if r.outcome == Some(TurnOutcome::Failure) {
            A::Failed
        } else {
            A::Exited
        };
    }
    if !r.fresh || r.quarantine.is_some() {
        return A::Unknown;
    }
    match r.base_state {
        Blocked | Waiting => A::Asking,
        Working => A::Working,
        Done => match r.outcome {
            Some(
                TurnOutcome::Failure
                | TurnOutcome::Interruption
                | TurnOutcome::Refusal
                | TurnOutcome::OutputLimit
                | TurnOutcome::UsageLimit,
            ) => A::Failed,
            Some(TurnOutcome::Success) if r.unseen || r.changed_files && !r.checked => A::Review,
            _ => A::Idle,
        },
    }
}
impl LeadStatus {
    /// Bound structure before deserializing. Quoted punctuation does not count.
    pub fn parse_json(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 262144 {
            return None;
        }
        let (mut quote, mut escape, mut depth, mut tokens) = (false, false, 0usize, 0);
        for &b in bytes {
            if escape {
                escape = false;
                continue;
            }
            if quote && b == b'\\' {
                escape = true;
                continue;
            }
            if b == b'"' {
                quote = !quote;
                continue;
            }
            if quote {
                continue;
            }
            match b {
                b'[' | b'{' => depth += 1,
                b']' | b'}' => depth = depth.checked_sub(1)?,
                b',' | b':' => (),
                _ => continue,
            }
            tokens += 1;
            if tokens > 4096 || depth > 16 {
                return None;
            }
        }
        let mut lead: Self = serde_json::from_slice(bytes).ok()?;
        lead.normalize();
        Some(lead)
    }
    pub fn normalize(&mut self) {
        let d = &mut self.details;
        for (field, n) in [
            (&mut d.prompt, 200),
            (&mut d.tool_name, 60),
            (&mut d.tool_input, 160),
            (&mut d.agent_type, 40),
            (&mut d.model, 120),
            (&mut d.last_assistant_message, 8000),
            (&mut d.interactive_prompt, 16000),
        ] {
            if let Some(v) = field {
                *v = v.trim().chars().take(n).collect()
            }
        }
        if let Some(v) = &mut d.prompt {
            *v = v.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        d.children.retain(|c| {
            !(c.kind == ChildKind::Command && c.residency == Some(Residency::Foreground))
        });
        d.background_commands.truncate(4);
        if self.state != Working {
            d.working_mode = None;
            d.background_commands.clear()
        }
        if !matches!(self.state, Blocked | Waiting) {
            d.ask_kind = None
        }
        if self.state != Done {
            d.outcome = None;
            d.failure = None;
            d.session_boundary = false
        }
    }
}

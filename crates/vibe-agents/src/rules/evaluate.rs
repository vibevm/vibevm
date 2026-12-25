#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A02-osc7501-and-rules#rules"
);
use super::*;
use crate::{AgentStatusRecord, BaseState, Confidence, SignalSource};
#[derive(Default)]
pub struct View<'a> {
    pub screen: Option<&'a str>,
    pub trusted: Option<&'a str>,
    pub text: Option<&'a str>,
    pub title: Option<&'a str>,
    pub clock: bool,
    pub whole_grid: bool,
    pub recorded_work: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Verdict {
    pub rule_id: String,
    pub hold: bool,
    pub strong: bool,
    pub requires_quiet: bool,
    pub source: SignalSource,
    pub confidence: Confidence,
}
impl Entry {
    fn matches(&self, s: &str) -> bool {
        self.compiled.as_ref().is_none_or(|r| r.is_match(s))
            && self.literal.as_ref().is_none_or(|v| s.contains(v))
            && self.terms.iter().all(|v| s.contains(v))
    }
    fn verdict(&self) -> Verdict {
        Verdict {
            rule_id: self.id.clone(),
            hold: self.state == "hold",
            strong: self.strength.as_deref() == Some("strong"),
            requires_quiet: self.requires_quiet,
            source: SignalSource::ScreenHint,
            confidence: Confidence::Low,
        }
    }
}
fn lines(s: &str, n: usize) -> Vec<&str> {
    let mut rows: Vec<_> = s
        .lines()
        .rev()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(n)
        .collect();
    rows.reverse();
    rows
}
impl Catalog {
    pub fn evaluate(&self, agent: Option<Tier1Agent>, v: &View<'_>) -> Option<Verdict> {
        let f = self
            .files
            .get(agent.map_or("unregistered-pane", Tier1Agent::slug))?;
        let tail = v.text.map(|s| s.to_lowercase());
        let region = |entry: &Entry| {
            if !v.clock && entry.without_clock.is_some() {
                return None;
            }
            match entry.region.as_str() {
                "text" => tail.as_deref(),
                "title" => v.title,
                _ if f
                    .profile
                    .as_ref()
                    .is_some_and(|p| p.screen_source == "trusted") =>
                {
                    v.trusted
                }
                _ => v.screen,
            }
        };
        let mut blocked = false;
        let mut idle = BTreeSet::new();
        for target in ["text", "screen", "title"] {
            let anchors: Vec<_> = f
                .anchors
                .iter()
                .filter(|a| a.region == target && region(a).is_some())
                .collect();
            let Some(s) = anchors.first().and_then(|a| region(a)) else {
                continue;
            };
            let mut last_block = false;
            let rows = lines(s, if v.whole_grid { usize::MAX } else { 12 });
            for (i, line) in rows.iter().enumerate() {
                for a in &anchors {
                    if !v.whole_grid && rows.len() - i > a.rows.unwrap_or(12) || !a.matches(line) {
                        continue;
                    }
                    match a.state.as_str() {
                        "hold" => return Some(a.verdict()),
                        "blocked" => {
                            last_block = true;
                            idle.clear()
                        }
                        "live" => {
                            last_block = false;
                            idle.clear()
                        }
                        _ => {
                            last_block = false;
                            idle.insert(&a.id);
                        }
                    }
                }
            }
            blocked |= last_block;
        }
        for r in &f.rules {
            let Some(s) = region(r) else { continue };
            if r.state == "idle"
                && (blocked
                    || v.recorded_work
                    || r.anchor.as_ref().is_some_and(|id| !idle.contains(id)))
            {
                continue;
            }
            if r.matches(&lines(s, r.rows.unwrap_or(12)).join("\n")) {
                return Some(r.verdict());
            }
        }
        None
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum IdleVerdict {
    Working,
    Completed,
    Failed(String),
    Pending,
}
/// Evaluate only after the pane appears idle. Never drives terminal input.
pub fn idle_turn(
    sent: u64,
    now: u64,
    commands: &[&str],
    tail: &str,
    row: Option<&AgentStatusRecord>,
) -> IdleVerdict {
    if let Some(r) = row {
        if r.base_state != BaseState::Done {
            return IdleVerdict::Working;
        }
        if r.fresh && r.state_started_ms >= sent {
            return IdleVerdict::Completed;
        }
    }
    if now.saturating_sub(sent) < 120000 {
        return IdleVerdict::Pending;
    }
    for line in lines(tail, 6) {
        let text = line.to_lowercase();
        let refusal = [
            "not found",
            "nicht gefunden",
            "unknown command",
            "not recognized",
            "is not recognized",
            "не найден",
            "не является",
            "не распозн",
            "permission denied",
            "отказано в доступе",
            "zugriff verweigert",
            "introuvable",
            "no se encontró",
            "is not permitted",
            "cannot be loaded",
        ]
        .iter()
        .any(|needle| text.contains(needle));
        if refusal
            && commands.iter().filter(|c| !c.is_empty()).any(|cmd| {
                text.split(|c: char| c.is_whitespace() || "'\"`:;()«»".contains(c))
                    .any(|word| {
                        word == cmd.to_lowercase()
                            || word.strip_suffix(".exe") == Some(cmd.to_lowercase().as_str())
                    })
            })
        {
            return IdleVerdict::Failed(line.into());
        }
    }
    IdleVerdict::Completed
}

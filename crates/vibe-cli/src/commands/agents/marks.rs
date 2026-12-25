#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use super::*;
use vibe_agents::{
    AgentId,
    attention::{DEFAULT_SNOOZE_MS, EventId, mark_agent_checked},
};
#[derive(Debug, clap::Args, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[arg(value_enum)]
    action: Action,
    id: String,
    #[arg(long)]
    minutes: Option<u64>,
}
#[derive(Debug, clap::ValueEnum, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Read,
    Unread,
    Check,
    Clear,
    Snooze,
}
pub(super) fn apply(o: Options) -> Result<serde_json::Value> {
    ensure!(
        o.minutes.is_none() || matches!(o.action, Action::Snooze),
        "minutes requires snooze"
    );
    let mut s = status::State::open()?;
    if matches!(o.action, Action::Check) {
        let id = AgentId(o.id);
        let row = s
            .engine
            .get(&id)
            .filter(|r| !r.ended)
            .context("unknown agent ID")?;
        let receipt = row.received_ms;
        mark_agent_checked(&mut s.engine, &id, receipt);
        ensure!(
            s.store.flush(&s.engine, s.now),
            "could not save review status"
        );
    } else {
        let id = EventId(o.id);
        let item = s
            .marks
            .get(&id)
            .filter(|i| !i.cleared)
            .context("unknown inbox event ID")?;
        let revision = item.revision;
        match o.action {
            Action::Read | Action::Unread => {
                s.marks.mark_read(
                    &id,
                    matches!(o.action, Action::Read),
                    s.now,
                    s.now,
                    revision,
                );
            }
            Action::Clear => {
                s.marks.clear_item(&id, s.now);
            }
            Action::Snooze => {
                let duration = match o.minutes {
                    Some(n) => n
                        .checked_mul(60000)
                        .filter(|d| *d > 0 && s.now.checked_add(*d).is_some())
                        .context("invalid minutes")?,
                    None => DEFAULT_SNOOZE_MS,
                };
                s.marks.snooze_item(&id, duration, s.now);
            }
            Action::Check => unreachable!(),
        }
        s.marks.save(&s.marks_path)?;
    }
    Ok(s.report())
}

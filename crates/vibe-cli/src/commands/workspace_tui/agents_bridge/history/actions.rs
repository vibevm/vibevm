#![deny(unsafe_code)]
use super::*;
use crate::commands::agents::runtime::request;
use serde_json::json;
use vibe_agents::sessions::{history::redact, journal::Event};

#[derive(Default)]
struct Transcript {
    lines: String,
    turns: Vec<String>,
    summary: String,
}
impl Transcript {
    fn load(id: &str) -> Option<Self> {
        let mut after = 0;
        let mut t = Self::default();
        loop {
            let page = request(
                "sessions.journal",
                json!({"id":id,"after":after,"limit":64}),
            )
            .ok()?;
            if page["truncated"] == true {
                return None;
            }
            for event in page["events"].as_array()? {
                let event: Event = serde_json::from_value(event.clone()).ok()?;
                let text = redact(&event.text());
                let label = match &event {
                    Event::Send { .. } => {
                        t.turns.push(text.clone());
                        format!("#{}", t.turns.len())
                    }
                    Event::Output(_) | Event::Compact(_) => {
                        t.summary = text.clone();
                        if let Some(last) = t.turns.last_mut() {
                            last.push('\n');
                            last.push_str(&text)
                        }
                        "→".into()
                    }
                    Event::Answer { request, choice } => format!("#{request}: {choice}"),
                    Event::Stage(target) => redact(target.as_deref().unwrap_or_default()),
                    _ => "·".into(),
                };
                t.lines.push_str(&format!("{label} {text}\n"));
            }
            if page["more"] != true {
                return Some(t);
            }
            after = page["boundary"].as_u64().filter(|n| *n > after)?;
        }
    }
}
pub(super) fn choose(app: &mut WorkspaceApp, key: K) -> Control<AppEvent> {
    let v = &mut app.roster.history;
    match key {
        K::Esc => {
            v.choosing = false;
            return Control::Changed;
        }
        K::Enter => {
            v.choosing = false;
            let n = v.turn.parse().unwrap_or(0);
            return run(app, K::Char('r'), Some(n));
        }
        K::Backspace => {
            v.turn.pop();
        }
        K::Char(c) if c.is_ascii_digit() && v.turn.len() < 9 => v.turn.push(c),
        _ => {}
    }
    v.notice = format!(
        "{} {} · Enter",
        app.lang.tr("Reply from turn", "Ответить от хода"),
        v.turn
    );
    Control::Changed
}
pub(super) fn run(app: &mut WorkspaceApp, key: K, turn: Option<usize>) -> Control<AppEvent> {
    let l = app.lang;
    let r = &mut app.roster;
    let v = &mut r.history;
    let Some(e) = v.hits().get(v.cursor).copied().cloned() else {
        return Control::Changed;
    };
    let live = r
        .snapshot
        .rows
        .iter()
        .find(|row| {
            row.owner.local
                && !row.ended
                && row.quarantine.is_none()
                && row
                    .owner
                    .session_id
                    .as_ref()
                    .map_or(&row.owner.id.0, |s| &s.0)
                    == &e.id
        })
        .map(|row| row.owner.id.clone());
    let journal = matches!(key, K::Char('ж' | 'Ж' | 'j' | 'J'));
    let handoff = matches!(key, K::Char('п' | 'П' | 'p' | 'P'));
    let reply = !journal && !handoff && key != K::Enter;
    if reply && turn.is_none() {
        v.choosing = true;
        v.turn.clear();
        return choose(app, K::Backspace);
    }
    #[cfg(test)]
    let fixture = r.fixture;
    #[cfg(not(test))]
    let fixture = false;
    let data = if !fixture && (journal || reply || handoff) {
        Transcript::load(&e.id)
    } else {
        None
    };
    if journal {
        v.transcript = data.map_or_else(
            || format!("{}\n{}\n{}", e.prompt, e.text, e.summary),
            |d| d.lines,
        );
        if !e.diff.is_empty() {
            let summary = v.chat.transcript(
                vibe_agents::chat::preferences::Turn {
                    diff: Some(&e.diff),
                    ..Default::default()
                },
                usize::MAX,
            );
            for line in summary {
                v.transcript.push('\n');
                v.transcript.push_str(&line);
            }
        }
        if v.transcript.trim().is_empty() {
            v.notice = l.tr("Journal unavailable", "Журнал недоступен").into()
        } else {
            v.journal = Some(0)
        }
        return Control::Changed;
    }
    if handoff {
        let summary = data
            .map(|t| t.summary)
            .filter(|s| !s.is_empty())
            .unwrap_or(e.summary);
        r.tab = Tab::Other;
        r.pult
            .stage
            .compose(Some((e.title, format!("{summary}\n{}", e.diff))));
        return Control::Changed;
    }
    let draft = if let Some(n) = turn {
        let Some(content) = n.checked_sub(1).and_then(|i| data.as_ref()?.turns.get(i)) else {
            v.notice = l.tr("Turn not found", "Ход не найден").into();
            return Control::Changed;
        };
        Some(format!("#{n}\n{content}"))
    } else {
        None
    };
    let agent = if let Some(id) = live {
        id
    } else {
        let pane = (!fixture)
            .then(|| request("sessions.resume", json!({"id":e.id,"launch":true})).ok())
            .flatten()
            .and_then(|reply| reply["pane"].as_str().map(str::to_owned));
        let Some(pane) = pane else {
            v.notice = l
                .tr(
                    "Cannot resume saved session",
                    "Не удалось возобновить сессию",
                )
                .into();
            return Control::Changed;
        };
        r.last = None;
        r.refresh();
        AgentId(pane)
    };
    let result = app.focus_agent(agent, !reply);
    if let Some(text) = draft
        && app.roster.tab != Tab::History
    {
        app.roster.pult.stage.compose(Some((e.title, text)))
    }
    result
}

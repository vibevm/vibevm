#![deny(unsafe_code)]
use super::*;
use chrono::{DateTime, Utc};
use vibe_agents::{
    TurnOutcome,
    sessions::history::{Entry, Index},
};
mod body;
#[cfg(test)]
mod frames;
mod render;
pub(super) use render::draw;
#[derive(Default)]
pub(super) struct ViewState {
    rows: Vec<Entry>,
    cursor: usize,
    query: String,
    pub(super) editing: bool,
    expanded: bool,
    ask: bool,
    enabled: bool,
    notice: String,
    journal: Option<usize>,
    now: i64,
    weekly: i64,
    index: Option<Index>,
}
impl ViewState {
    fn hits(&self) -> Vec<&Entry> {
        self.rows
            .iter()
            .filter(|e| e.matches(&self.query, self.enabled))
            .collect()
    }
    pub(super) fn refresh(&mut self, s: &StatusSnapshot, path: &std::path::Path) {
        self.now = Utc::now().timestamp_millis();
        let index_path = path.join("history.sqlite");
        if self.index.is_none() && self.enabled {
            match Index::open(&index_path, true) {
                Ok(i) => self.index = i,
                Err(_) => {
                    self.enabled = false;
                    self.notice = "History index unavailable".into()
                }
            }
        }
        let source = path.join("sessions.sqlite");
        let mut rows = if source.is_file() {
            vibe_agents::sessions::history::native(&source, self.now, self.enabled)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        for row in &s.rows {
            if !row.owner.local
                || row.quarantine.is_some()
                || (row.received_ms as i64) < self.now - 30 * 86_400_000
            {
                continue;
            }
            let d = &row.lead.details;
            let title = row.owner.id.0.clone();
            let mut e = Entry {
                id: row
                    .owner
                    .session_id
                    .as_ref()
                    .map_or_else(|| title.clone(), |x| x.0.clone()),
                title,
                provider: row.owner.provider.map_or("", Tier1Agent::slug).into(),
                path: row.owner.workspace.worktree_id.clone(),
                started_ms: row.received_ms as i64,
                status: match row.outcome {
                    Some(TurnOutcome::OutputLimit | TurnOutcome::UsageLimit) => "limit",
                    Some(
                        TurnOutcome::Failure | TurnOutcome::Interruption | TurnOutcome::Refusal,
                    ) => "interrupted",
                    Some(TurnOutcome::Success) => "success",
                    None => "unknown",
                }
                .into(),
                subtitle: row.owner.workspace.worktree_id.clone(),
                prompt: d.prompt.clone().unwrap_or_default(),
                summary: d.last_assistant_message.clone().unwrap_or_default(),
                ..Default::default()
            };
            e.sanitize();
            if !rows.iter().any(|x| x.id == e.id) {
                rows.push(e)
            }
        }
        if let Some(index) = &mut self.index {
            let mut sync = || -> vibe_agents::sessions::journal::Result<_> {
                index.retain_month(self.now)?;
                for e in &rows {
                    if !self.rows.iter().any(|old| {
                        old.id == e.id
                            && old.started_ms == e.started_ms
                            && old.text == e.text
                            && old.summary == e.summary
                            && old.prompt == e.prompt
                            && old.status == e.status
                    }) {
                        index.put(e.clone())?
                    }
                }
                Ok((index.search("", self.now)?, index.weekly_cents(self.now)?))
            };
            match sync() {
                Ok((saved, cents)) => {
                    rows = saved;
                    self.weekly = cents
                }
                Err(_) => self.notice = "History index unavailable".into(),
            }
        }
        rows.sort_by_key(|e| std::cmp::Reverse(e.started_ms));
        let previous = self.hits().get(self.cursor).map(|e| e.id.clone());
        self.rows = rows;
        self.cursor = self
            .hits()
            .iter()
            .position(|e| Some(&e.id) == previous.as_ref())
            .unwrap_or_default();
    }
}
pub(super) fn input(app: &mut WorkspaceApp, k: KeyEvent) -> Option<Control<AppEvent>> {
    let r = &mut app.roster;
    let v = &mut r.history;
    let l = app.lang;
    v.notice.clear();
    if v.ask {
        match k.code {
            K::Enter => {
                v.enabled = true;
                v.rows.clear();
                r.last = None
            }
            K::Esc => {}
            _ => return Some(Control::Changed),
        }
        v.ask = false;
        v.editing = true;
        return Some(Control::Changed);
    }
    if v.editing {
        match k.code {
            K::Esc => {
                v.query.clear();
                v.editing = false
            }
            K::Enter => v.editing = false,
            K::Backspace => {
                v.query.pop();
            }
            K::Char(c) if !c.is_control() && v.query.len() < 1024 => v.query.push(c),
            _ => return None,
        }
        v.cursor = 0;
        return Some(Control::Changed);
    }
    if let Some(top) = v.journal {
        match k.code {
            K::Esc | K::Char('ж' | 'Ж' | 'j' | 'J') => v.journal = None,
            K::Up => v.journal = Some(top.saturating_sub(1)),
            K::Down => v.journal = Some(top.saturating_add(1)),
            _ => return None,
        }
        return Some(Control::Changed);
    }
    match k.code {
        K::Up => v.cursor = v.cursor.saturating_sub(1),
        K::Down => v.cursor = (v.cursor + 1).min(v.hits().len().saturating_sub(1)),
        K::F(9) => v.expanded = !v.expanded,
        K::Esc => r.tab = Tab::Other,
        K::Char('/') => {
            v.ask = !v.enabled;
            v.editing = true
        }
        K::Enter
        | K::Char('о' | 'О' | 'r' | 'R' | 'п' | 'П' | 'p' | 'P' | 'ж' | 'Ж' | 'j' | 'J') => {
            let Some(e) = v.hits().get(v.cursor).copied().cloned() else {
                return Some(Control::Changed);
            };
            match k.code {
                K::Char('ж' | 'Ж' | 'j' | 'J') => v.journal = Some(0),
                K::Char('п' | 'П' | 'p' | 'P') => {
                    r.tab = Tab::Other;
                    r.pult
                        .stage
                        .compose(Some((e.title, format!("{}\n{}", e.summary, e.diff))));
                }
                _ => {
                    let Some(row) = r.snapshot.rows.iter().find(|row| {
                        row.owner.id.0 == e.title
                            && row
                                .owner
                                .session_id
                                .as_ref()
                                .map_or(&row.owner.id.0, |s| &s.0)
                                == &e.id
                            && row.owner.local
                            && !row.ended
                            && row.quarantine.is_none()
                    }) else {
                        v.notice = l
                            .tr(
                                "No attached writer for this session",
                                "Нет подключённого агента для этой сессии",
                            )
                            .into();
                        return Some(Control::Changed);
                    };
                    let agent = row.owner.id.clone();
                    let result = app.focus_agent(agent, k.code == K::Enter);
                    if k.code != K::Enter && app.roster.tab != Tab::History {
                        app.roster.pult.stage.compose(Some((e.title, e.summary)));
                    }
                    return Some(result);
                }
            }
        }
        _ => return None,
    }
    Some(Control::Changed)
}

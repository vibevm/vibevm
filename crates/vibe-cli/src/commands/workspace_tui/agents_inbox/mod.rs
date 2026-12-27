#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
pub(super) mod decisions;
mod input;
mod render;
mod render_zero;
#[cfg(test)]
mod vis1b_inbox_frames;
use super::{Theme, UiLang};
pub(crate) use input::InboxAction;
pub(crate) use render::draw;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};
use vibe_agents::{
    AgentId, AgentStatusRecord, AttentionState as State, StatusSnapshot,
    attention::{ActivityItem, ActivityMarksStore, EventId, SetScope},
};
use vibe_safefs::identity_key as fold;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grouping {
    #[default]
    Status,
    None,
    Project,
    Worktree,
    Agent,
}
#[derive(Default)]
pub(crate) struct ThreadInfo {
    pub project: String,
    pub branch: String,
    pub title: String,
    pub child: bool,
    pub keywords: Vec<String>,
}
#[derive(Default)]
pub(crate) struct Filter {
    pub query: String,
    pub state: Option<State>,
    pub unreads_only: bool,
    pub prioritize_unreads: bool,
    pub grouping: Grouping,
    pub compact: bool,
    pub hide_children: bool,
    pub expand_read: bool,
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Ask,
    Failed,
    Review,
    Read,
    Named(String),
    Flat,
}
struct Row {
    item: ActivityItem,
    section: Section,
    live: Option<AgentStatusRecord>,
    priority: bool,
}
// Review summaries offer local triage, never terminal input or an implicit tab switch.
struct SuggestionCard<'a> {
    title: &'static str,
    summary: &'a str,
    primary: &'static str,
    options: [&'static str; 3],
}
impl Row {
    fn suggestion_summary(&self) -> Option<&str> {
        if self.item.attention_state != State::Review {
            return None;
        }
        self.item
            .summary
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    }
    fn suggestion(&self, l: UiLang) -> Option<SuggestionCard<'_>> {
        Some(SuggestionCard {
            title: l.tr("Suggested review", "Предлагается проверка"),
            summary: self.suggestion_summary()?,
            primary: l.tr("Open", "Открыть"),
            options: [
                l.tr("Mark read", "Прочитано"),
                l.tr("Snooze 15m", "Отложить 15 мин"),
                l.tr("Clear", "Убрать"),
            ],
        })
    }

    fn asking(&self) -> bool {
        self.item.attention_state == State::Asking
            && self
                .live
                .as_ref()
                .is_some_and(|r| r.attention_state == State::Asking && !r.ended)
    }
}
#[derive(Default)]
pub(crate) struct Inbox {
    pub titles: BTreeMap<vibe_agents::sets::SetMember, String>,
    pub filter: Filter,
    pub info: BTreeMap<AgentId, ThreadInfo>,
    rows: Vec<Row>,
    cursor: usize,
    committed: BTreeMap<EventId, (u64, Section, bool)>,
    opened: BTreeSet<(EventId, u64)>,
    acknowledged: BTreeMap<AgentId, u64>,
    collapsed: usize,
    now: u64,
    day: render_zero::Day,
    undo_clear: Option<(EventId, u64)>,
    answer: Option<(EventId, u8, bool)>,
}

/// Heads get first claim on the budget. Overflow is still browsable.
pub(crate) fn retain_history(
    mut items: Vec<&ActivityItem>,
) -> (Vec<&ActivityItem>, Vec<&ActivityItem>) {
    items.sort_by_key(|i| (Reverse(i.created_ms), &i.event_id));
    let mut counts = BTreeMap::new();
    let mut history = Vec::new();
    let mut overflow = Vec::new();
    let mut rest = Vec::new();
    let mut budget = 80usize;
    for i in items {
        if i.attention_state == State::Working {
            history.push(i);
            continue;
        }
        let count = counts.entry((&i.host_id, &i.agent_id)).or_insert(0);
        *count += 1;
        if *count == 1 {
            if budget > 0 || !i.read {
                history.push(i);
                budget = budget.saturating_sub(1)
            } else {
                overflow.push(i)
            }
        } else if *count <= 5 {
            rest.push(i)
        }
    }
    history.extend(rest.into_iter().take(budget));
    history.sort_by_key(|i| (Reverse(i.created_ms), &i.event_id));
    (history, overflow)
}
fn matches_query(
    q: &str,
    i: &ActivityItem,
    live: Option<&AgentStatusRecord>,
    info: Option<&ThreadInfo>,
) -> bool {
    let hit = |s: &str| fold(s).contains(q);
    q.is_empty()
        || hit(&i.agent_id.0)
        || hit(&i.host_id.0)
        || i.summary.as_deref().is_some_and(hit)
        || info.is_some_and(|m| {
            hit(&m.project) || hit(&m.branch) || hit(&m.title) || m.keywords.iter().any(|k| hit(k))
        })
        || live.is_some_and(|r| {
            let d = &r.lead.details;
            hit(&r.owner.workspace.worktree_id)
                || [
                    &d.prompt,
                    &d.interactive_prompt,
                    &d.last_assistant_message,
                    &d.tool_input,
                    &d.tool_name,
                ]
                .into_iter()
                .flatten()
                .any(|s| hit(s))
        })
}
impl Inbox {
    pub fn suggestion_focused(&self) -> bool {
        self.rows
            .get(self.cursor)
            .and_then(Row::suggestion_summary)
            .is_some()
    }
    pub fn selected(&self) -> Option<&ActivityItem> {
        self.rows.get(self.cursor).map(|r| &r.item)
    }
    pub fn refresh(
        &mut self,
        snapshot: &StatusSnapshot,
        marks: &ActivityMarksStore,
        scope: Option<&SetScope>,
        now: u64,
    ) {
        self.now = now;
        self.expire_undo(now);
        let selected = self.selected().map(|i| i.event_id.clone());
        let f = &self.filter;
        let q = fold(f.query.get(..2048.min(f.query.len())).unwrap_or_default());
        let mut committed = BTreeMap::new();
        let mut rows = Vec::new();
        self.collapsed = 0;
        let statuses: BTreeMap<_, _> = snapshot
            .rows
            .iter()
            .map(|r| ((&r.owner.workspace.host, &r.owner.id), r))
            .collect();
        let visible: Vec<_> = marks
            .visible(now)
            .filter(|i| scope.is_none_or(|s| s.contains(&i.agent_id)))
            .collect();
        self.day = render_zero::Day::collect(snapshot, &visible, scope, now);
        let mut latest = BTreeMap::new();
        for i in &visible {
            let entry = latest
                .entry((&i.host_id, &i.agent_id))
                .or_insert((i.created_ms, &i.event_id));
            if (i.created_ms, &i.event_id) > *entry {
                *entry = (i.created_ms, &i.event_id);
            }
        }
        let (history, overflow) = retain_history(visible);
        for i in history.into_iter().chain(overflow) {
            let info = self.info.get(&i.agent_id);
            let live = statuses
                .get(&(&i.host_id, &i.agent_id))
                .copied()
                .filter(|r| r.turn_id == i.turn_id);
            let state = i.attention_state;
            let todo = state == State::Asking
                && live.is_some_and(|r| r.attention_state == State::Asking && !r.ended);
            if state == State::Asking && !todo {
                let superseded = latest
                    .get(&(&i.host_id, &i.agent_id))
                    .is_some_and(|&(t, eid)| t >= i.created_ms && eid != &i.event_id);
                let pinned = self
                    .committed
                    .get(&i.event_id)
                    .is_some_and(|v| v.0 == i.created_ms && v.1 == Section::Ask);
                if superseded || !pinned {
                    continue;
                }
            }
            if f.query.len() > 2048
                || f.state.is_some_and(|s| state != s)
                || (f.hide_children && info.is_some_and(|m| m.child))
                || !matches_query(&q, i, live, info)
                || (f.unreads_only
                    && i.read
                    && !todo
                    && !self.opened.contains(&(i.event_id.clone(), i.created_ms)))
            {
                continue;
            }
            let entry = self
                .committed
                .get(&i.event_id)
                .filter(|v| v.0 == i.created_ms)
                .cloned()
                .unwrap_or_else(|| {
                    let section = match state {
                        State::Asking if todo => Section::Ask,
                        _ if i.read => Section::Read,
                        State::Failed => Section::Failed,
                        _ => Section::Review,
                    };
                    (i.created_ms, section, !i.read || todo)
                });
            let priority = entry.2;
            let section = match f.grouping {
                Grouping::Status => entry.1.clone(),
                Grouping::None => Section::Flat,
                Grouping::Project => {
                    Section::Named(info.map(|m| m.project.clone()).unwrap_or_default())
                }
                Grouping::Worktree => Section::Named(
                    live.map(|r| r.owner.workspace.worktree_id.clone())
                        .unwrap_or_default(),
                ),
                Grouping::Agent => Section::Named(i.agent_id.0.clone()),
            };
            committed.insert(i.event_id.clone(), entry);
            if section == Section::Read && !f.expand_read {
                self.collapsed += 1;
                continue;
            }
            rows.push(Row {
                item: i.clone(),
                section,
                live: live.cloned(),
                priority,
            });
        }
        rows.sort_by(|a, b| {
            (
                &a.section,
                f.prioritize_unreads && !a.priority,
                Reverse(a.item.created_ms),
                &a.item.event_id,
            )
                .cmp(&(
                    &b.section,
                    f.prioritize_unreads && !b.priority,
                    Reverse(b.item.created_ms),
                    &b.item.event_id,
                ))
        });
        self.committed = committed;
        self.opened
            .retain(|(id, t)| self.committed.get(id).is_some_and(|v| v.0 == *t));
        self.cursor = rows
            .iter()
            .position(|r| Some(&r.item.event_id) == selected.as_ref())
            .unwrap_or(self.cursor.min(rows.len().saturating_sub(1)));
        self.rows = rows;
        if self.answer.as_ref().is_some_and(|(id, _, _)| {
            !self
                .rows
                .iter()
                .any(|r| r.asking() && &r.item.event_id == id)
        }) {
            self.answer = None;
        }
    }
    /// Called by the viewport only after the selected detail is available.
    pub fn preview_ready(&mut self, marks: &mut ActivityMarksStore, now: u64) -> bool {
        let Some(i) = self.selected().cloned() else {
            return false;
        };
        if i.read || i.manual_unread || self.acknowledged.get(&i.agent_id) == Some(&i.created_ms) {
            return false;
        }
        self.acknowledged.insert(i.agent_id, i.created_ms);
        self.opened.insert((i.event_id.clone(), i.created_ms));
        marks.mark_all_visible_read(&[i.event_id], now) > 0
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "../w10_c1_frames_b.rs"]
mod w10_c1_frames_b;

use super::agents_bridge::format_agent_detail;

use crate::commands::tree::tui::theme::{Role, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use vibe_agents::{
    AskKind, TurnOutcome,
    sets::{HostQualifiedId, SetMember},
};

fn detail(r: &Row) -> &str {
    if let Some(summary) = r.item.summary.as_deref() {
        return summary;
    }
    if let Some(live) = r
        .live
        .as_ref()
        .filter(|l| l.attention_state == r.item.attention_state && l.turn_id == r.item.turn_id)
    {
        let d = &live.lead.details;
        return d
            .interactive_prompt
            .as_deref()
            .or(d.tool_input.as_deref())
            .or(d.last_assistant_message.as_deref())
            .or(d.prompt.as_deref())
            .unwrap_or("");
    }
    match r.item.host_id.0.as_str() {
        "local" => "",
        host => host,
    }
}
fn label(r: &Row, l: UiLang) -> String {
    match r.item.attention_state {
        State::Asking => match r.item.ask_kind {
            Some(AskKind::Question) => l.tr("question", "вопрос"),
            Some(AskKind::Permission) => l.tr("permission", "разрешение"),
            _ => l.tr("decision needed", "нужно решение"),
        },
        State::Failed if r.item.outcome == Some(TurnOutcome::Interruption) => {
            l.tr("interrupted", "прерван")
        }
        State::Failed if r.item.outcome == Some(TurnOutcome::Refusal) => {
            l.tr("model refusal", "отказ модели")
        }
        State::Failed if r.item.outcome == Some(TurnOutcome::OutputLimit) => {
            l.tr("hit output limit", "упёрся в лимит ответа")
        }
        State::Failed if r.item.outcome == Some(TurnOutcome::UsageLimit) => {
            l.tr("account usage limit", "лимит аккаунта")
        }
        State::Failed if detail(r).starts_with("job ") => l.tr("CI failed", "CI упал"),
        State::Failed => l.tr("failed", "упал"),
        State::Review => l.tr("for review", "к проверке"),
        State::Working => l.tr("working", "работает"),
        State::Unknown => l.tr("unknown", "неизвестно"),
        State::Idle => l.tr("idle", "простаивает"),
        State::Exited => l.tr("exited", "завершён"),
    }
    .into()
}
fn clip_ellipsis(text: &str, max: usize, ascii: bool) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    if UnicodeWidthStr::width(text) <= max {
        return text.to_owned();
    }
    let suffix = if ascii { "..." } else { "…" };
    let sw = UnicodeWidthStr::width(suffix);
    if max <= sw {
        return suffix.chars().take(max).collect();
    }
    let limit = max - sw;
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cw > limit {
            break;
        }
        out.push(ch);
        used += cw;
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.push_str(suffix);
    out
}

fn wrap_preview(text: &str, max_width: usize, max_lines: usize, ascii: bool) -> Vec<String> {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    if max_width == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut wrapped = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            wrapped.push(String::new());
            continue;
        }
        let mut line = String::new();
        let mut used = 0;
        for word in raw.split_whitespace() {
            let ww = UnicodeWidthStr::width(word);
            if used > 0 && used + 1 + ww <= max_width {
                line.push(' ');
                line.push_str(word);
                used += 1 + ww;
                continue;
            }
            if used > 0 {
                wrapped.push(std::mem::take(&mut line));
                used = 0;
            }
            if ww <= max_width {
                line.push_str(word);
                used = ww;
                continue;
            }
            for ch in word.chars() {
                let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
                if used > 0 && used + cw > max_width {
                    wrapped.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(ch);
                used += cw;
            }
        }
        if !line.is_empty() {
            wrapped.push(line);
        }
    }
    if wrapped.len() > max_lines {
        let rest = wrapped.split_off(max_lines - 1).join(" ");
        wrapped.push(clip_ellipsis(&rest, max_width, ascii));
    }
    wrapped
}

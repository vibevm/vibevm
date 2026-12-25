#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#search"
);
use super::{
    Screen, UiLang,
    search_everywhere::{Activation, Category, Item, Match, SearchState, Target},
};
use std::{cmp::Reverse, collections::BTreeSet};
use unicode_segmentation::UnicodeSegmentation;
use vibe_agents::{AgentId, AgentStatusRecord, AttentionState as State, HostId, StatusSnapshot};
use vibe_safefs::identity_key as fold;

pub(crate) const BADGE: &str = "AGT";
pub(crate) fn hint(l: UiLang) -> String {
    format!(
        "Enter: {} [{}] {} · Alt+Enter: {}",
        l.tr("open in", "открыть в"),
        Screen::Agents.digit(),
        l.tr("Agents", "Агенты"),
        l.tr("enter agent", "войти в агента")
    )
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct Identity {
    pub host: HostId,
    pub worktree: String,
    pub group: String,
    pub tab: String,
    pub agent: AgentId,
    pub session: Option<vibe_agents::SessionId>,
}
#[derive(Clone, Default)]
pub(crate) struct Placement {
    pub title: String,
    pub repo: String,
    pub branch: String,
    pub group: String,
    pub tab: String,
    pub snippets: Vec<String>,
    pub aliases: Vec<HostId>,
    pub current_tab: bool,
    pub current_tree: bool,
    pub order: usize,
    pub focused_ms: u64,
    pub created_ms: u64,
}
#[derive(Default)]
pub(crate) struct Chips {
    pub hosts: BTreeSet<HostId>,
    pub repos: BTreeSet<String>,
}
impl Chips {
    pub fn contains(&self, token: &str) -> bool {
        token
            .strip_prefix("host:")
            .is_some_and(|host| self.hosts.contains(&HostId::from(host)))
            || token
                .strip_prefix("repo:")
                .is_some_and(|repo| self.repos.contains(repo))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Quality {
    Intent,
    Visible,
    Prefix,
    Evidence,
    Partial,
    Fuzzy,
}
#[derive(Debug, Clone)]
pub(crate) struct Hit {
    pub id: Identity,
    pub title: String,
    pub quality: Quality,
    pub highlights: Vec<(usize, usize)>,
    pub snippet: Option<(String, (usize, usize))>,
    pub subtitle: String,
}
impl Hit {
    /// The shell owns the category and serializable target variants.
    pub fn as_match(&self, category: Category, target: Target, score: i64) -> Match {
        Match {
            item: Item {
                title: self.title.clone(),
                subtitle: self.subtitle.clone(),
                aliases: vec![],
                category,
                target,
            },
            score,
            highlights: self.highlights.clone(),
            recent: false,
        }
    }
}
fn available(r: &AgentStatusRecord) -> bool {
    (!r.ended && r.attention_state != State::Exited)
        || (r.resume_kept && r.resume_retired != Some(true))
}
fn identity(r: &AgentStatusRecord, p: &Placement) -> Identity {
    Identity {
        host: r.owner.workspace.host.clone(),
        worktree: r.owner.workspace.worktree_id.clone(),
        group: p.group.clone(),
        tab: p.tab.clone(),
        agent: r.owner.id.clone(),
        session: r.owner.session_id.clone(),
    }
}
pub(crate) fn age(now: u64, last: u64, l: UiLang) -> Option<String> {
    if last == 0 {
        return None;
    }
    let mins = now.checked_sub(last)? / 60_000;
    Some(match mins {
        0 => format!("{}{}", (now - last) / 1000, l.tr("s", "с")),
        1..=59 => format!("{mins}{}", l.tr("m", "м")),
        60..=1439 => format!("{}{}", mins / 60, l.tr("h", "ч")),
        _ => format!("{}{}", mins / 1440, l.tr("d", "д")),
    })
}
fn latest(r: &AgentStatusRecord, p: &Placement, now: u64) -> u64 {
    [r.received_ms, p.focused_ms, p.created_ms]
        .into_iter()
        .filter(|t| *t <= now)
        .max()
        .unwrap_or(0)
}
fn bucket(now: u64, last: u64) -> u64 {
    if last == 0 {
        return u64::MAX;
    }
    match (now - last) / 3_600_000 {
        0 => 0,
        1..=23 => 1,
        24..=167 => 2,
        h => 2 + h / 168,
    }
}
fn subtitle(r: &AgentStatusRecord, p: &Placement, now: u64, l: UiLang) -> String {
    let label = r.label();
    let mut parts = vec![l.tr(&label.en, &label.ru).to_owned()];
    if r.unseen {
        parts.push("●".into())
    }
    if let Some(token) = age(now, latest(r, p, now), l) {
        parts.push(token)
    }
    if let Some(provider) = r.owner.provider {
        parts.push(provider.slug().into())
    }
    if r.owner.workspace.host.0 != "local" {
        parts.push(format!("[{}]", r.owner.workspace.host.0));
    }
    if !p.repo.is_empty() {
        parts.push(format!("[{}]", p.repo))
    }
    if !p.branch.is_empty() {
        parts.push(p.branch.clone())
    }
    parts.join(" · ")
}
/// Convert a folded match back to UTF-8 boundaries in the original graphemes.
fn highlight(text: &str, needle: &str) -> Option<(usize, usize)> {
    let start = fold(text).find(needle)?;
    let mut pos = 0;
    let mut first = None;
    for (i, g) in text.grapheme_indices(true) {
        pos += fold(g).len();
        if pos > start {
            first.get_or_insert(i);
        }
        if pos >= start + needle.len() {
            return Some((first?, i + g.len()));
        }
    }
    None
}
fn cjk(c: char) -> bool {
    matches!(c,'\u{3040}'..='\u{30ff}'|'\u{3400}'..='\u{9fff}'|'\u{ac00}'..='\u{d7af}'|'\u{20000}'..='\u{323af}')
}
fn subsequence(text: &str, q: &str) -> bool {
    let mut chars = text.chars();
    q.chars().all(|c| chars.any(|x| x == c))
}
fn evidence(hit: &mut Hit, r: &AgentStatusRecord, p: &Placement, q: &str) -> Option<Quality> {
    use Quality::*;
    let title = fold(&hit.title);
    if q.chars().count() == 1 && cjk(q.chars().next()?) {
        return title.starts_with(q).then_some(Partial);
    }
    if title == q {
        return Some(Visible);
    }
    if title.starts_with(q) {
        return Some(Prefix);
    }
    if q.chars().count() == 1 {
        return title.contains(q).then_some(Partial);
    }
    if fold(&r.owner.id.0) == q {
        return Some(Intent);
    }
    let kind = if r.owner.structured {
        "chat"
    } else {
        "terminal tab"
    };
    let fields = [&p.repo, &p.branch, &hit.id.worktree, kind].map(fold);
    if fields.iter().any(|s| s == q) {
        return Some(Evidence);
    }
    if title.contains(q) || fields.iter().any(|s| s.contains(q)) {
        return Some(Partial);
    }
    let details = &r.lead.details;
    let label = r.label();
    let snippets = p.snippets.iter().map(String::as_str).chain(
        [
            details.prompt.as_deref(),
            details.last_assistant_message.as_deref(),
            details.agent_type.as_deref(),
            r.owner.provider.map(|v| v.slug()),
            hit.id.session.as_ref().map(|s| s.0.as_str()),
            Some(&label.en),
            Some(&label.ru),
            Some(&hit.id.agent.0),
        ]
        .into_iter()
        .flatten(),
    );
    let mut seen = BTreeSet::new();
    for text in snippets {
        if seen.insert(text)
            && let Some(range) = highlight(text, q)
        {
            hit.snippet.get_or_insert_with(|| (text.into(), range));
            return Some(Fuzzy);
        }
    }
    (subsequence(&title, q) || fields.iter().any(|s| subsequence(s, q))).then_some(Fuzzy)
}
/// Rank only for a new query or changed filters, not on badge churn.
pub(crate) fn rank(
    snapshot: &StatusSnapshot,
    query: &str,
    chips: &Chips,
    placement: impl Fn(&AgentStatusRecord) -> Placement,
    now: u64,
    l: UiLang,
) -> Vec<Hit> {
    if query.len() > 2048 || query.split_whitespace().count() > 32 {
        return vec![];
    }
    let q = fold(query);
    let tokens: Vec<_> = q.split_whitespace().collect();
    let empty = tokens.is_empty();
    let mut results = Vec::new();
    for r in snapshot.rows.iter().filter(|r| available(r)) {
        let p = placement(r);
        let id = identity(r, &p);
        if !chips.hosts.is_empty()
            && !chips.hosts.contains(&id.host)
            && !p.aliases.iter().any(|h| chips.hosts.contains(h))
            || !chips.repos.is_empty() && !chips.repos.contains(&p.repo)
        {
            continue;
        }
        let title = if p.title.is_empty() {
            id.agent.0.clone()
        } else {
            p.title.clone()
        };
        let mut hit = Hit {
            id,
            title,
            quality: Quality::Intent,
            highlights: vec![],
            snippet: None,
            subtitle: subtitle(r, &p, now, l),
        };
        if !tokens.iter().all(|token| {
            let Some(quality) = evidence(&mut hit, r, &p, token) else {
                return false;
            };
            hit.quality = hit.quality.max(quality);
            if let Some(range) = highlight(&hit.title, token) {
                hit.highlights.push(range)
            }
            true
        }) {
            continue;
        }
        hit.highlights.sort();
        hit.highlights.dedup();
        let last = latest(r, &p, now);
        let placement = (!p.current_tab, !p.current_tree);
        let urgency = if empty {
            0
        } else {
            match r.attention_state {
                State::Asking => 0,
                State::Failed => 1,
                State::Review => 2,
                State::Working => 3,
                _ => 4,
            }
        };
        let key = (
            hit.quality,
            urgency,
            if empty { 0 } else { bucket(now, last) },
            placement,
            Reverse(last),
            p.order,
        );
        results.push((key, hit));
    }
    results.sort_by(|(a, x), (b, y)| (a, &x.id).cmp(&(b, &y.id)));
    results.into_iter().map(|(_, hit)| hit).collect()
}
#[derive(Default)]
pub(crate) struct LiveRows {
    pub hits: Vec<Hit>,
    pub closed_ms: Option<u64>,
    pub chips: Chips,
    tick: Option<u64>,
}
impl LiveRows {
    pub fn expired(&self, now: u64) -> bool {
        self.closed_ms.is_some_and(|t| now.saturating_sub(t) >= 300)
    }
    pub fn refresh(
        &mut self,
        snapshot: &StatusSnapshot,
        placement: impl Fn(&AgentStatusRecord) -> Placement,
        now: u64,
        changed: bool,
        l: UiLang,
    ) {
        if self.expired(now) || !changed && self.tick == Some(now / 30_000) {
            return;
        }
        self.tick = Some(now / 30_000);
        for hit in &mut self.hits {
            if let Some((r, p)) = snapshot
                .rows
                .iter()
                .filter(|r| r.owner.id == hit.id.agent)
                .map(|r| (r, placement(r)))
                .find(|(r, p)| identity(r, p) == hit.id)
            {
                hit.subtitle = subtitle(r, &p, now, l)
            }
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Defer,
    Discard,
    Open { agent_id: AgentId, foreground: bool },
    Notice(&'static str),
}
pub(crate) struct Guard<'a> {
    pub ranked_query: &'a str,
    pub pending: bool,
    pub explicit: Option<(&'a str, &'a Identity)>,
    pub dropped: bool,
    pub displayed: &'a Identity,
}
/// A fresh inventory of worktrees and tabs, including tabs no longer occupied.
#[derive(Default)]
pub(crate) struct Inventory {
    pub trees: BTreeSet<(HostId, String)>,
    pub tabs: Vec<Identity>,
    pub live: BTreeSet<Identity>,
}
impl Inventory {
    pub fn from_snapshot(
        snapshot: &StatusSnapshot,
        placement: impl Fn(&AgentStatusRecord) -> Placement,
    ) -> Self {
        let mut inventory = Self::default();
        for r in &snapshot.rows {
            let id = identity(r, &placement(r));
            inventory
                .trees
                .insert((id.host.clone(), id.worktree.clone()));
            if available(r) {
                inventory.live.insert(id.clone());
            }
            inventory.tabs.push(id);
        }
        inventory
    }
    fn validate(&self, id: &Identity, l: UiLang) -> Result<(), Decision> {
        if !self.trees.contains(&(id.host.clone(), id.worktree.clone())) {
            return Err(Decision::Notice(l.tr("Worktree removed", "Дерево удалено")));
        }
        let mut tabs = self.tabs.iter().filter(|t| {
            t.host == id.host && t.worktree == id.worktree && t.group == id.group && t.tab == id.tab
        });
        let tab = tabs.next();
        if tab.is_none() || tabs.next().is_some() {
            return Err(Decision::Notice(l.tr("Tab closed", "Вкладка закрыта")));
        }
        if tab != Some(id) || !self.live.contains(id) {
            return Err(Decision::Notice(
                l.tr("Agent already closed", "Агент уже закрыт"),
            ));
        }
        Ok(())
    }
}
/// Stage reveal without changing focus. Only Open commits selection and dismisses F1.
pub(crate) fn activate(
    state: &SearchState,
    guard: Guard<'_>,
    id: &Identity,
    mode: Activation,
    l: UiLang,
    before: &Inventory,
    reveal: impl FnOnce(&Identity) -> Inventory,
) -> Decision {
    let explicit = guard.explicit == Some((state.query.as_str(), id));
    if guard.displayed != id || guard.dropped && !explicit {
        return Decision::Discard;
    }
    if state.query != guard.ranked_query || guard.pending && !explicit {
        return Decision::Defer;
    }
    if let Err(reason) = before
        .validate(id, l)
        .and_then(|_| reveal(id).validate(id, l))
    {
        return reason;
    }
    Decision::Open {
        agent_id: id.agent.clone(),
        foreground: matches!(mode, Activation::Alternate),
    }
}

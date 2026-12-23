#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#badge");
use super::{ActivityMarksStore, Language};
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type SetScope = BTreeSet<AgentId>;
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadgeSummary {
    pub waiting_count: usize,
    pub asking_count: usize,
    pub failed_count: usize,
    pub review_unseen_count: usize,
    pub unread_inbox_count: usize,
    pub total_attention: usize,
    pub outside_set_waiting: usize,
}
impl BadgeSummary {
    pub fn compute(
        snapshot: &StatusSnapshot,
        marks: &ActivityMarksStore,
        scope: Option<&SetScope>,
        now: u64,
    ) -> Self {
        let mut summary = Self::default();
        let mut subjects = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let included = |id: &AgentId| scope.is_none_or(|s| s.contains(id));
        for r in &snapshot.rows {
            let id = &r.owner.id;
            if !seen.insert(id) {
                continue;
            }
            use AttentionState::*;
            if !included(id) {
                summary.outside_set_waiting +=
                    usize::from(matches!(r.attention_state, Asking | Failed));
                continue;
            }
            match r.attention_state {
                Asking => summary.asking_count += 1,
                Failed => summary.failed_count += 1,
                Review if r.unseen => summary.review_unseen_count += 1,
                _ => continue,
            }
            subjects.insert(id);
        }
        for item in marks
            .visible(now)
            .filter(|i| !i.read && included(&i.agent_id))
        {
            summary.unread_inbox_count += 1;
            subjects.insert(&item.agent_id);
        }
        summary.waiting_count = summary.asking_count + summary.failed_count;
        summary.total_attention = subjects.len();
        summary
    }
}
pub fn format_window_title(
    summary: &BadgeSummary,
    lang: Language,
    enabled: bool,
) -> Option<String> {
    (enabled && summary.waiting_count > 0).then(|| {
        format!(
            "vibevm · {} {}",
            summary.waiting_count,
            match lang {
                Language::Ru => "ждут",
                Language::En => "waiting",
            }
        )
    })
}
/// Caller wraps forward/backward in this order; never leave the selected set.
pub fn waiting_order(snapshot: &StatusSnapshot, scope: Option<&SetScope>) -> Vec<AgentId> {
    let mut order = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for r in &snapshot.rows {
        let id = &r.owner.id;
        if scope.is_some_and(|s| !s.contains(id)) || !seen.insert(id) {
            continue;
        }
        let rank = match r.attention_state {
            AttentionState::Asking => 0,
            AttentionState::Failed => 1,
            AttentionState::Review if r.unseen => 2,
            _ => continue,
        };
        order.insert((rank, r.state_started_ms, id));
    }
    let waiting = order.first().is_some_and(|v| v.0 < 2);
    order
        .into_iter()
        .filter(|v| !waiting || v.0 < 2)
        .map(|v| v.2.clone())
        .collect()
}

/// Canonical execution host, workspace id. Filter retired/archived rows before projection.
pub type WorkspaceKey = (HostId, String);
pub fn unread_workspaces(
    visible: &BTreeSet<WorkspaceKey>,
    parents: &BTreeMap<WorkspaceKey, WorkspaceKey>,
    unread: impl IntoIterator<Item = WorkspaceKey>,
    direct: &BTreeMap<HostId, HostId>,
) -> usize {
    let canonical = |(host, id): WorkspaceKey| (direct.get(&host).cloned().unwrap_or(host), id);
    let links: BTreeMap<_, _> = parents
        .iter()
        .map(|(k, v)| (canonical(k.clone()), canonical(v.clone())))
        .collect();
    let mut kept = BTreeSet::new();
    for key in visible.iter().cloned().map(canonical) {
        let mut current = &key;
        while kept.insert(current.clone()) {
            let Some(parent) = links.get(current) else {
                break;
            };
            current = parent;
        }
    }
    unread
        .into_iter()
        .map(canonical)
        .filter(|k| kept.contains(k))
        .collect::<BTreeSet<_>>()
        .len()
}

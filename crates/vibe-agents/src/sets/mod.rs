#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#sets");
mod store;
use crate::{AgentStatusRecord, AttentionState, HostId, RailGroup};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub use store::SetStore;
pub const PINNED: &str = "pinned";
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HostQualifiedId {
    pub host: HostId,
    pub id: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SetMember {
    Agent(HostQualifiedId),
    Worktree(HostQualifiedId),
    Chat(HostQualifiedId),
}
impl SetMember {
    pub fn key(&self) -> &HostQualifiedId {
        match self {
            Self::Agent(k) | Self::Worktree(k) | Self::Chat(k) => k,
        }
    }
    pub fn agent(row: &AgentStatusRecord) -> Self {
        Self::Agent(HostQualifiedId {
            host: row.owner.workspace.host.clone(),
            id: row.owner.id.0.clone(),
        })
    }
    pub fn resolve(
        id: &str,
        host: Option<&HostId>,
        catalog: &[Self],
    ) -> Result<Self, &'static str> {
        let mut matches = catalog
            .iter()
            .filter(|m| m.key().id == id && host.is_none_or(|h| h == &m.key().host));
        let first = matches.next().ok_or("unknown member")?;
        if matches.any(|m| m != first) {
            return Err("ambiguous member");
        }
        Ok(first.clone())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedSet {
    pub id: String,
    pub name: String,
    pub members: Vec<SetMember>,
    pub collapsed: bool,
    pub phone_default: bool,
}
impl NamedSet {
    pub fn title(&self, ru: bool) -> &str {
        if self.id == PINNED && self.name == "Pinned" && ru {
            "Закреплённые"
        } else {
            &self.name
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    #[default]
    All,
    OnlySet(String),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhoneSetView {
    pub sets: Vec<NamedSet>,
    pub selector: View,
    pub show_pinned_in_groups: bool,
}
#[derive(Debug)]
pub struct Band<'a> {
    pub set: &'a NamedSet,
    pub rows: Vec<SetMember>,
    pub waiting: usize,
}
#[derive(Default, Debug)]
pub struct VisibleGroups<'a> {
    pub bands: Vec<Band<'a>>,
    pub groups: BTreeMap<RailGroup, Vec<SetMember>>,
    pub outside_set_summary: usize,
    pub total: usize,
    pub waiting: usize,
}
impl SetStore {
    /// Supply the entire accessible snapshot. The outside warning deliberately ignores text filters.
    pub fn resolve_visible_groups<'a>(
        &'a self,
        view: &View,
        records: &[AgentStatusRecord],
        visible: impl Fn(&SetMember) -> bool,
    ) -> VisibleGroups<'a> {
        let index: BTreeMap<_, _> = records.iter().map(|r| (SetMember::agent(r), r)).collect();
        let waits = |m: &SetMember| {
            index
                .get(m)
                .is_some_and(|r| r.label().group == RailGroup::WaitingForYou)
        };
        let mut out = VisibleGroups::default();
        let mut included = BTreeSet::new();
        let mut placed = BTreeSet::new();
        for set in self.sets() {
            if matches!(view,View::OnlySet(id) if id!=&set.id) {
                continue;
            }
            included.extend(set.members.iter());
            let rows: Vec<_> = set
                .members
                .iter()
                .filter(|m| {
                    (!matches!(m, SetMember::Agent(_)) || index.contains_key(m)) && visible(m)
                })
                .cloned()
                .collect();
            if rows.is_empty() && *view == View::All {
                continue;
            }
            placed.extend(rows.iter().cloned());
            out.bands.push(Band {
                set,
                waiting: rows.iter().filter(|m| waits(m)).count(),
                rows,
            });
        }
        for (m, r) in &index {
            if *view != View::All {
                if !included.contains(m) && waits(m) {
                    out.outside_set_summary += 1
                }
                continue;
            }
            if visible(m) && (placed.insert(m.clone()) || self.show_pinned_in_groups) {
                out.groups
                    .entry(r.label().group)
                    .or_default()
                    .push(m.clone())
            }
        }
        for (g, rows) in &mut out.groups {
            rows.sort_by_key(|m| {
                let r = index[m];
                if *g == RailGroup::WaitingForYou {
                    (
                        r.attention_state == AttentionState::Failed,
                        r.state_started_ms,
                    )
                } else {
                    (false, u64::MAX - r.state_started_ms)
                }
            })
        }
        out.total = placed.len();
        out.waiting = placed.iter().filter(|m| waits(m)).count();
        out
    }
}

#[cfg(test)]
mod tests;

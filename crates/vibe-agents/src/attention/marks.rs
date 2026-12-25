#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#marks");
use super::{Context, Target};
use crate::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

pub const DEFAULT_SNOOZE_MS: u64 = 900_000;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EventId(pub String);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityItem {
    pub event_id: EventId,
    pub agent_id: AgentId,
    pub host_id: HostId,
    pub turn_id: Option<TurnId>,
    pub attention_state: AttentionState,
    pub outcome: Option<TurnOutcome>,
    pub ask_kind: Option<AskKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub created_ms: u64,
    pub read: bool,
    pub cleared: bool,
    pub snoozed_until_ms: Option<u64>,
    pub revision: u64,
    pub read_at_ms: Option<u64>,
    pub cleared_at_ms: Option<u64>,
    pub manual_unread: bool,
}
impl ActivityItem {
    /// The producer assigns a stable, globally unique id, reused on replay only.
    pub fn new(event_id: EventId, r: &AgentStatusRecord, created_ms: u64) -> Self {
        let d = &r.lead.details;
        let summary = match r.attention_state {
            AttentionState::Asking => d
                .interactive_prompt
                .as_deref()
                .or(d.tool_input.as_deref())
                .or(d.prompt.as_deref()),
            _ => d
                .interactive_prompt
                .as_deref()
                .or(d.last_assistant_message.as_deref())
                .or(d.tool_input.as_deref())
                .or(d.prompt.as_deref()),
        }
        .filter(|s| !s.trim().is_empty())
        .map(String::from);
        Self {
            event_id,
            agent_id: r.owner.id.clone(),
            host_id: r.owner.workspace.host.clone(),
            turn_id: r.turn_id.clone(),
            attention_state: r.attention_state,
            outcome: r.outcome,
            ask_kind: r.ask_kind,
            summary,
            created_ms,
            read: false,
            cleared: false,
            snoozed_until_ms: None,
            revision: 0,
            read_at_ms: None,
            cleared_at_ms: None,
            manual_unread: false,
        }
    }
    pub fn visible(&self, now: u64) -> bool {
        !self.cleared && self.snoozed_until_ms.is_none_or(|t| now >= t)
    }
    pub fn patch(&self) -> SyncMarkPatch {
        SyncMarkPatch {
            event_id: self.event_id.clone(),
            host_id: self.host_id.clone(),
            revision: self.revision,
            base_revision: self.revision.saturating_sub(1),
            read_at_ms: self.read_at_ms,
            cleared_at_ms: self.cleared_at_ms,
            manual_unread: self.manual_unread,
            snoozed_until_ms: self.snoozed_until_ms,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncMarkPatch {
    pub event_id: EventId,
    pub host_id: HostId,
    pub revision: u64,
    pub base_revision: u64,
    pub read_at_ms: Option<u64>,
    pub cleared_at_ms: Option<u64>,
    pub manual_unread: bool,
    pub snoozed_until_ms: Option<u64>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct MarkSnapshot {
    pub epoch: String,
    pub revision: u64,
    pub reset: bool,
    pub unchanged: bool,
    pub items: BTreeMap<EventId, Option<ActivityItem>>,
}
fn epoch() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}
#[derive(Debug, Serialize, Deserialize)]
pub struct ActivityMarksStore {
    items: BTreeMap<EventId, ActivityItem>,
    #[serde(skip, default = "epoch")]
    epoch: String,
    #[serde(skip)]
    revision: u64,
    #[serde(skip)]
    changed: BTreeMap<EventId, u64>,
    #[serde(skip)]
    floor: u64,
    #[serde(skip)]
    active: Option<(AgentId, Option<TurnId>)>,
}
impl Default for ActivityMarksStore {
    fn default() -> Self {
        Self {
            items: BTreeMap::new(),
            epoch: epoch(),
            revision: 0,
            changed: BTreeMap::new(),
            floor: 0,
            active: None,
        }
    }
}
impl ActivityMarksStore {
    pub fn get(&self, id: &EventId) -> Option<&ActivityItem> {
        self.items.get(id)
    }
    pub fn visible(&self, now: u64) -> impl Iterator<Item = &ActivityItem> {
        self.items.values().filter(move |i| i.visible(now))
    }
    pub fn insert(&mut self, item: ActivityItem) -> bool {
        let id = item.event_id.clone();
        if self.items.contains_key(&id)
            || matches!(
                id.0.as_str(),
                "" | "__proto__" | "constructor" | "prototype"
            )
        {
            return false;
        }
        self.items.insert(id.clone(), item);
        self.note(&id);
        true
    }
    fn note(&mut self, id: &EventId) {
        self.revision += 1;
        self.changed.insert(id.clone(), self.revision);
        if self.changed.len() > 6000 {
            self.floor = self.revision;
            self.changed.clear()
        }
    }
    pub fn snapshot(&self, since: Option<(&str, u64)>) -> MarkSnapshot {
        let cursor = since
            .filter(|(e, r)| *e == self.epoch && *r >= self.floor && *r <= self.revision)
            .map(|p| p.1);
        let items = if let Some(r) = cursor {
            self.changed
                .iter()
                .filter(|(_, rev)| **rev > r)
                .map(|(k, _)| (k.clone(), self.get(k).cloned()))
                .collect()
        } else {
            self.items
                .iter()
                .map(|(k, v)| (k.clone(), Some(v.clone())))
                .collect()
        };
        MarkSnapshot {
            epoch: self.epoch.clone(),
            revision: self.revision,
            reset: cursor.is_none(),
            unchanged: cursor == Some(self.revision),
            items,
        }
    }
    /// Run at the end of a batch, protecting all newly written events.
    pub fn prune(&mut self, live: &BTreeSet<AgentId>, written: &BTreeSet<EventId>) {
        if self.items.len() <= 500 {
            return;
        }
        let mut old: Vec<_> = self
            .items
            .values()
            .filter(|i| !live.contains(&i.agent_id) && !written.contains(&i.event_id))
            .map(|i| (i.created_ms, i.event_id.clone()))
            .collect();
        old.sort();
        for (_, id) in old.into_iter().take(self.items.len() - 450) {
            self.items.remove(&id);
            self.note(&id)
        }
    }
    fn edit(&mut self, id: &EventId, f: impl FnOnce(&mut ActivityItem)) -> bool {
        let Some(item) = self.items.get_mut(id) else {
            return false;
        };
        if item.revision >= u64::MAX - 1 {
            return false;
        }
        let old = item.clone();
        f(item);
        if *item == old {
            return false;
        }
        item.revision += 1;
        self.note(id);
        true
    }
    pub fn toggle_read(&mut self, id: &EventId, now: u64) -> bool {
        self.edit(id, |i| {
            if !i.cleared {
                i.read = !i.read;
                i.manual_unread = !i.read;
                i.read_at_ms = i.read.then_some(now)
            }
        })
    }
    pub fn mark_read(
        &mut self,
        id: &EventId,
        read: bool,
        up_to: u64,
        now: u64,
        expected_revision: u64,
    ) -> bool {
        let cutoff = up_to.min(now);
        self.edit(id, |i| {
            if i.revision != expected_revision
                || i.cleared
                || i.created_ms > cutoff
                || i.read_at_ms.is_some_and(|t| t > cutoff)
            {
                return;
            }
            i.read = read;
            i.read_at_ms = read.then_some(cutoff);
            i.manual_unread = !read
        })
    }
    pub fn mark_all_visible_read(&mut self, visible_ids: &[EventId], now: u64) -> usize {
        visible_ids
            .iter()
            .filter(|id| {
                self.edit(id, |i| {
                    if i.visible(now) && !i.read {
                        i.read = true;
                        i.manual_unread = false;
                        i.read_at_ms = Some(now)
                    }
                })
            })
            .count()
    }
    pub fn clear_item(&mut self, id: &EventId, now: u64) -> bool {
        self.edit(id, |i| {
            if !i.cleared {
                i.cleared = true;
                i.cleared_at_ms = Some(now);
                i.manual_unread = false;
                i.snoozed_until_ms = None
            }
        })
    }
    pub fn undo_clear(&mut self, id: &EventId) -> bool {
        self.edit(id, |i| {
            i.cleared = false;
            i.cleared_at_ms = None;
        })
    }
    pub fn snooze_item(&mut self, id: &EventId, duration_ms: u64, now: u64) -> bool {
        self.edit(id, |i| {
            if !i.cleared {
                i.snoozed_until_ms = Some(now.saturating_add(duration_ms))
            }
        })
    }
    /// Apply a complete mark for a known event. Equal generations join conservatively;
    /// only a causal successor may explicitly undo a clear or read.
    pub fn apply_patch(&mut self, p: &SyncMarkPatch, now: u64) -> bool {
        let Some(i) = self.items.get_mut(&p.event_id) else {
            return false;
        };
        if i.host_id != p.host_id
            || p.revision == 0
            || p.revision == u64::MAX
            || p.base_revision >= p.revision
            || p.revision < i.revision
            || p.base_revision > i.revision
            || p.read_at_ms == Some(0)
            || p.cleared_at_ms == Some(0)
        {
            return false;
        }
        let old = i.clone();
        let concurrent = p.base_revision < i.revision;
        let clamp = |t: u64| t.min(now);
        i.read_at_ms = if concurrent || p.read_at_ms.is_some() {
            i.read_at_ms.max(p.read_at_ms).map(clamp)
        } else {
            None
        };
        i.read = i.read_at_ms.is_some();
        i.cleared_at_ms = if concurrent {
            i.cleared_at_ms.max(p.cleared_at_ms)
        } else {
            p.cleared_at_ms
        }
        .map(clamp);
        i.cleared = i.cleared_at_ms.is_some();
        i.manual_unread =
            !i.read && !i.cleared && (p.manual_unread || concurrent && i.manual_unread);
        i.snoozed_until_ms = if i.cleared {
            None
        } else if concurrent {
            i.snoozed_until_ms.max(p.snoozed_until_ms)
        } else {
            p.snoozed_until_ms
        };
        i.revision = p.revision;
        if old == *i {
            return false;
        }
        self.note(&p.event_id);
        true
    }
    /// Persist before releasing any effects. Stable ids make a failed save retryable.
    pub fn record_event(
        &mut self,
        router: &mut super::Router,
        event: &StatusEvent,
        id: EventId,
        context: Context,
        now: u64,
        path: &Path,
    ) -> io::Result<super::Delivery> {
        if let StatusEvent::Upsert(row) = event {
            let recordable = context.gate().is_ok()
                && !context.list_only
                && matches!(
                    row.attention_state,
                    AttentionState::Asking | AttentionState::Review | AttentionState::Failed
                );
            if recordable && let Some(item) = self.get(&id) {
                if item.host_id != row.owner.workspace.host
                    || item.agent_id != row.owner.id
                    || item.turn_id != row.turn_id
                    || item.attention_state != row.attention_state
                {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                return Ok(router.event(event, context, item.read || !item.visible(now), now));
            }
            let stale: Vec<_> = self
                .items
                .values()
                .filter(|i| {
                    !i.cleared
                        && i.attention_state == AttentionState::Asking
                        && i.host_id == row.owner.workspace.host
                        && i.agent_id == row.owner.id
                        && i.event_id != id
                })
                .map(|i| i.event_id.clone())
                .collect();
            if recordable || !stale.is_empty() {
                let prev = (
                    self.items.clone(),
                    self.revision,
                    self.changed.clone(),
                    self.floor,
                );
                for old in &stale {
                    self.clear_item(old, now);
                }
                if recordable && !self.insert(ActivityItem::new(id.clone(), row, now)) {
                    (self.items, self.revision, self.changed, self.floor) = prev;
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                if let Err(e) = self.save(path) {
                    (self.items, self.revision, self.changed, self.floor) = prev;
                    return Err(e);
                }
            }
        }
        Ok(router.event(event, context, false, now))
    }
    /// Call when the active subject changes as well as on trusted input.
    pub fn acknowledge(
        &mut self,
        engine: &mut StatusEngine,
        target: &Target,
        c: Context,
        last_input: Option<u64>,
        now: u64,
    ) -> bool {
        if !c.on_stage
            || !engine
                .get(&target.agent_id)
                .is_some_and(|r| Target::from(r) == *target)
        {
            return false;
        }
        let subject = (target.agent_id.clone(), target.turn_id.clone());
        let same = self.active.as_ref().is_none_or(|v| v == &subject);
        self.active = Some(subject);
        if !c.present(last_input, now) {
            return false;
        }
        let ids: Vec<_> = self
            .items
            .values()
            .filter(|i| {
                i.agent_id == target.agent_id
                    && i.turn_id == target.turn_id
                    && i.host_id == target.workspace.host
                    && i.visible(now)
            })
            .collect();
        if same && ids.iter().any(|i| i.manual_unread) {
            return false;
        }
        let keys: Vec<_> = ids.iter().map(|i| i.event_id.clone()).collect();
        let changed = self.mark_all_visible_read(&keys, now) > 0;
        if engine.get(&target.agent_id).is_some_and(|r| r.unseen) {
            mark_agent_opened(engine, &target.agent_id, now);
            true
        } else {
            changed
        }
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let store: Self = serde_json::from_reader(std::fs::File::open(path)?)?;
        if store.items.iter().any(|(id, i)| {
            id != &i.event_id
                || i.revision == u64::MAX
                || i.read != i.read_at_ms.is_some()
                || i.cleared != i.cleared_at_ms.is_some()
        }) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(store)
    }
}
pub fn mark_agent_opened(engine: &mut StatusEngine, id: &AgentId, now: u64) {
    engine.mark_seen(id, now)
}
pub fn mark_agent_checked(engine: &mut StatusEngine, id: &AgentId, now: u64) {
    engine.mark_checked(id, now)
}

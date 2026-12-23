#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#marks");
use super::{ActivityMarksStore, EventId, SyncMarkPatch};
use crate::HostId;
use std::collections::BTreeMap;

/// One queue per execution host. Event ids are already host-side wire ids;
/// enqueue only explicit local actions, never local removal or received edits.
pub struct DirectSync {
    host: HostId,
    queued: BTreeMap<EventId, SyncMarkPatch>,
    sending: BTreeMap<EventId, SyncMarkPatch>,
    send_at: u64,
    retry_at: u64,
    refresh: Option<(u64, u64)>,
    failures: u8,
}
impl DirectSync {
    pub fn new(host: HostId) -> Self {
        Self {
            host,
            queued: BTreeMap::new(),
            sending: BTreeMap::new(),
            send_at: 0,
            retry_at: 0,
            refresh: None,
            failures: 0,
        }
    }
    pub fn enqueue(&mut self, mut patch: SyncMarkPatch, now: u64) {
        if patch.host_id != self.host {
            return;
        }
        let id = &patch.event_id;
        if let Some(old) = self.queued.get(id).or_else(|| self.sending.get(id)) {
            if old.revision >= patch.revision {
                return;
            }
            if self.queued.contains_key(id) {
                patch.base_revision = old.base_revision;
            }
        }
        self.queued.insert(id.clone(), patch);
        self.send_at = now.saturating_add(100);
    }
    pub fn take_batch(&mut self, now: u64) -> Vec<SyncMarkPatch> {
        if now < self.send_at.max(self.retry_at) || !self.sending.is_empty() {
            return vec![];
        }
        while self.sending.len() < 1500 {
            let Some((id, p)) = self.queued.pop_first() else {
                break;
            };
            self.sending.insert(id, p);
        }
        self.sending.values().cloned().collect()
    }
    pub fn complete(&mut self, success: bool, now: u64) {
        if success {
            self.sending.clear();
            self.retry_at = 0;
            return;
        }
        for (id, p) in std::mem::take(&mut self.sending) {
            self.queued
                .entry(id)
                .and_modify(|new| new.base_revision = p.base_revision)
                .or_insert(p);
        }
        self.retry_at = now.saturating_add(2000);
    }
    pub fn receive(&self, store: &mut ActivityMarksStore, p: &SyncMarkPatch, now: u64) -> bool {
        p.host_id == self.host
            && !self.queued.contains_key(&p.event_id)
            && !self.sending.contains_key(&p.event_id)
            && store.apply_patch(p, now)
    }
    pub fn changed(&mut self, now: u64) {
        let start = self.refresh.map_or(now, |s| s.0);
        self.refresh = Some((
            start,
            now.saturating_add(250).min(start.saturating_add(1000)),
        ))
    }
    pub fn take_refresh(&mut self, now: u64) -> bool {
        if self.refresh.is_some_and(|(_, due)| now >= due) {
            self.refresh = None;
            true
        } else {
            false
        }
    }
    pub fn read_result(&mut self, success: bool, now: u64) {
        if success {
            self.failures = 0
        } else {
            let wait = if self.failures == 0 { 1000 } else { 4000 };
            self.failures = 1;
            self.refresh = Some((now, now.saturating_add(wait)))
        }
    }
}

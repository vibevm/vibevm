#![deny(unsafe_code)]
//! Restart cache. Only persistence ages use wall time, never live deadlines.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#signals");
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};
#[derive(Deserialize, Serialize)]
struct Saved {
    row: AgentStatusRecord,
    wall_ms: u64,
}
pub struct Store {
    path: PathBuf,
    lock: Option<File>,
    ages: BTreeMap<AgentId, u64>,
}
impl Store {
    /// Hold an exclusive sibling lock across the read/replace cycle. Fail closed.
    pub fn open(
        path: &Path,
        wall_ms: u64,
        placed: impl Fn(&AgentId) -> bool,
    ) -> (Self, StatusEngine) {
        Self::load(path, wall_ms, placed, false)
    }
    /// A short-lived client of a running host. Preserve its projection rather
    /// than simulating a host restart. Never use to resume reducer processing.
    pub fn projection(path: &Path, wall_ms: u64) -> (Self, StatusEngine) {
        Self::load(path, wall_ms, |_| true, true)
    }
    fn load(
        path: &Path,
        wall_ms: u64,
        placed: impl Fn(&AgentId) -> bool,
        projection: bool,
    ) -> (Self, StatusEngine) {
        let mut engine = StatusEngine::default();
        let mut store = Self {
            path: path.into(),
            lock: None,
            ages: BTreeMap::new(),
        };
        let load = || -> io::Result<(File, Vec<Saved>)> {
            let lock = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(path.with_added_extension("lock"))?;
            if projection {
                lock.lock()?;
            } else {
                lock.try_lock()?;
            }
            let data = match File::open(path) {
                Ok(f) => serde_json::from_reader(f)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
                Err(e) => return Err(e),
            };
            Ok((lock, data))
        };
        if let Ok((lock, data)) = load() {
            store.lock = Some(lock);
            for Saved {
                mut row,
                wall_ms: saved,
            } in data
            {
                let id = row.owner.id.clone();
                if !placed(&id) && wall_ms.saturating_sub(saved) > 604800000 {
                    continue;
                }
                store.ages.insert(id.clone(), saved);
                if !projection {
                    row.program_status = None;
                    row.restored_unconfirmed = row.base_state != Done;
                    row.fresh = !row.restored_unconfirmed && row.source.is_some();
                    row.received_ms = 0;
                    row.state_started_ms = 0;
                    row.attention_state = derive_attention(&row);
                }
                let mut slot = Slot::new(row);
                slot.hidden = slot.row.ended;
                engine.slots.insert(id, slot);
            }
        }
        (store, engine)
    }
    pub fn disabled(&self) -> bool {
        self.lock.is_none()
    }
    pub fn flush(&mut self, engine: &StatusEngine, wall_ms: u64) -> bool {
        if self.disabled() {
            return false;
        }
        let rows: Vec<_> = engine
            .slots
            .values()
            .filter(|s| s.row.resume_kept)
            .map(|s| {
                let mut row = s.row.clone();
                row.program_status = None;
                let t = self.ages.entry(row.owner.id.clone()).or_insert(wall_ms);
                if !row.restored_unconfirmed && !s.hidden {
                    *t = wall_ms
                }
                Saved { row, wall_ms: *t }
            })
            .collect();
        let save = || -> io::Result<()> {
            let mut f =
                tempfile::NamedTempFile::new_in(self.path.parent().unwrap_or(Path::new(".")))?;
            serde_json::to_writer(&mut f, &rows)?;
            f.as_file().sync_all()?;
            f.persist(&self.path)?;
            Ok(())
        };
        save().is_ok()
    }
}
impl StatusEngine {
    pub fn sweep(&mut self, mut alive: impl FnMut(&PaneOwner) -> Option<bool>) {
        for (id, s) in &mut self.slots {
            if !s.hidden
                && s.row.owner.local
                && s.row.restored_unconfirmed
                && alive(&s.row.owner) == Some(false)
            {
                s.hidden = true;
                s.row.ended = true;
                s.row.resume_kept = true;
                s.row.attention_state = derive_attention(&s.row);
                self.events.push(StatusEvent::Removed(id.clone()))
            }
        }
    }
    /// A mirror receipt is keyed by the host revision, not the host clock.
    pub fn mirror(&mut self, mut row: AgentStatusRecord, revision: u64, now: u64) -> bool {
        let id = row.owner.id.clone();
        if row.owner.local
            || self.slots.get(&id).is_some_and(|s| {
                s.row.owner.local
                    || s.row.owner.workspace.host != row.owner.workspace.host
                    || s.revision.is_some_and(|n| revision <= n)
            })
        {
            return false;
        }
        row.received_ms = now;
        row.state_started_ms = now;
        if let Some(p) = &mut row.program_status {
            p.observed_at_ms = now
        }
        row.fresh = !row.restored_unconfirmed && row.source.is_some();
        row.attention_state = derive_attention(&row);
        let mut slot = Slot::new(row.clone());
        slot.revision = Some(revision);
        self.slots.insert(id, slot);
        self.events.push(StatusEvent::Upsert(Box::new(row)));
        true
    }
}

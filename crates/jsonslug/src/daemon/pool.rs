//! Per-identity admission and leases. Eviction fences before waiting, drops the connection before unfencing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Operation, Request, dispatch, projection_queue};
use crate::{Error, EvalRunner, Result, Store};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
struct Slot {
    db: Store,
    due: Option<Instant>,
}
struct Entry {
    slot: Arc<Mutex<Slot>>,
    used: Instant,
    leases: usize,
}
#[derive(Default)]
struct Index {
    entries: HashMap<PathBuf, Entry>,
    fenced: HashSet<PathBuf>,
}
#[derive(Default)]
pub(super) struct Pool {
    index: Mutex<Index>,
    drained: Condvar,
}
fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| Error::Invalid("database pool unavailable"))
}
fn identity(p: &Path) -> Result<PathBuf> {
    crate::platform::private_parent(p)?;
    let mut key = p.components().collect::<PathBuf>();
    #[cfg(windows)]
    {
        key = PathBuf::from(
            key.to_str()
                .ok_or(Error::Invalid("non-text path"))?
                .to_lowercase(),
        );
    }
    Ok(std::mem::take(&mut key))
}
impl Slot {
    fn flush(&mut self) -> Result<()> {
        if self.due.is_some() {
            projection_queue::flush(&mut self.db)?;
            self.due = None
        }
        Ok(())
    }
    fn close(&mut self) -> Result<()> {
        self.flush()?;
        let busy: i64 = self
            .db
            .conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy != 0 {
            return Err(Error::Invalid("checkpoint busy; retry eviction"));
        }
        self.db.conn.flush_prepared_statement_cache();
        Ok(())
    }
}
impl Pool {
    pub fn call(&self, r: &Request, runner: &EvalRunner) -> Result<serde_json::Value> {
        let key = identity(&r.db)?;
        let slot = {
            let mut i = lock(&self.index)?;
            if i.fenced.contains(&key) {
                return Err(Error::Invalid("database eviction in progress"));
            }
            if !i.entries.contains_key(&key) {
                if i.entries.len() >= 32 {
                    let victim = i
                        .entries
                        .iter()
                        .filter(|(k, e)| e.leases == 0 && !i.fenced.contains(*k))
                        .min_by_key(|(_, e)| e.used)
                        .map(|(k, _)| k.clone())
                        .ok_or(Error::Limit("active databases"))?;
                    Self::remove(&mut i, &victim)?;
                }
                let db = Store::open(&r.db)?;
                i.entries.insert(
                    key.clone(),
                    Entry {
                        slot: Arc::new(Mutex::new(Slot { db, due: None })),
                        used: Instant::now(),
                        leases: 0,
                    },
                );
            }
            let e = i.entries.get_mut(&key).ok_or(Error::Schema)?;
            e.leases += 1;
            e.slot.clone()
        };
        let result = (|| {
            let mut s = lock(&slot)?;
            let (v, dirty) = dispatch::run(&mut s.db, r, runner)?;
            if dirty {
                s.due = Some(projection_queue::schedule())
            }
            if matches!(r.op, Operation::Flush) {
                s.due = None
            }
            Ok(v)
        })();
        drop(slot);
        let mut i = lock(&self.index)?;
        let e = i.entries.get_mut(&key).ok_or(Error::Schema)?;
        e.leases -= 1;
        e.used = Instant::now();
        self.drained.notify_all();
        result
    }
    fn remove(i: &mut Index, key: &Path) -> Result<()> {
        if let Some(e) = i.entries.get(key) {
            lock(&e.slot)?.close()?;
        }
        i.entries.remove(key);
        Ok(())
    }
    pub fn evict(&self, p: &Path) -> Result<()> {
        let key = identity(p)?;
        let mut i = lock(&self.index)?;
        if !i.fenced.insert(key.clone()) {
            return Err(Error::Invalid("database eviction in progress"));
        }
        while i.entries.get(&key).is_some_and(|e| e.leases != 0) {
            i = self
                .drained
                .wait(i)
                .map_err(|_| Error::Invalid("database pool unavailable"))?;
        }
        let result = Self::remove(&mut i, &key);
        i.fenced.remove(&key);
        result
    }
    pub fn sweep(&self, all: bool) -> Result<()> {
        let mut i = lock(&self.index)?;
        let mut expired = vec![];
        for (k, e) in &i.entries {
            if e.leases != 0 || i.fenced.contains(k) {
                continue;
            }
            if all || e.used.elapsed() >= Duration::from_secs(45) {
                expired.push(k.clone());
                continue;
            }
            let mut s = lock(&e.slot)?;
            if s.due.is_some_and(|due| Instant::now() >= due) && s.flush().is_err() {
                s.due = Some(Instant::now() + Duration::from_secs(1))
            }
        }
        for k in expired {
            Self::remove(&mut i, &k)?;
        }
        Ok(())
    }
}

//! Publish immutable scan results without holding a lock during discovery.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-catalog");
use super::{SystemLauncher, SystemScanEnv};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};

/// One complete scan, shared without copying launcher strings.
/// ```
/// let snapshot = vibe_app::SystemCatalogSnapshot::default();
/// assert_eq!(snapshot.revision, 0);
/// ```
#[derive(Clone, Debug, Default)]
pub struct SystemCatalogSnapshot {
    pub revision: u64,
    pub entries: Arc<[SystemLauncher]>,
}

#[derive(Default)]
struct State {
    next: Mutex<u64>,
    current: RwLock<SystemCatalogSnapshot>,
    previous: RwLock<SystemCatalogSnapshot>,
}

/// Shared stale-while-revalidate system catalog.
/// ```
/// let cache = vibe_app::SystemCatalogCache::default();
/// assert!(cache.snapshot_immediate().entries.is_empty());
/// ```
#[derive(Clone, Default)]
pub struct SystemCatalogCache(Arc<State>);
impl SystemCatalogCache {
    /// Read the published revision without waiting on filesystem work or a writer.
    /// ```
    /// let cache = vibe_app::SystemCatalogCache::default();
    /// assert_eq!(cache.snapshot_immediate().revision, 0);
    /// ```
    pub fn snapshot_immediate(&self) -> SystemCatalogSnapshot {
        // One slot always remains readable, including during publication.
        loop {
            for slot in [&self.0.current, &self.0.previous] {
                if let Ok(value) = slot.try_read() {
                    return value.clone();
                }
            }
        }
    }

    /// Start a scan. An older scan finishing late cannot replace newer data.
    /// ```
    /// let cache = vibe_app::SystemCatalogCache::default();
    /// cache.refresh_in_background(Default::default()).join().unwrap();
    /// assert_eq!(cache.snapshot_immediate().revision, 1);
    /// ```
    pub fn refresh_in_background(&self, env: SystemScanEnv) -> JoinHandle<()> {
        let state = self.0.clone();
        let revision = {
            let mut n = state.next.lock().unwrap_or_else(|e| e.into_inner());
            *n += 1;
            *n
        };
        thread::spawn(move || {
            let snapshot = SystemCatalogSnapshot {
                revision,
                entries: env.scan().into(),
            };
            // Serialize publication only. Drop the displaced catalog outside the locks.
            let _publish = state.next.lock().unwrap_or_else(|e| e.into_inner());
            if state
                .current
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .revision
                >= revision
            {
                return;
            }
            let old = std::mem::replace(
                &mut *state.current.write().unwrap_or_else(|e| e.into_inner()),
                snapshot.clone(),
            );
            *state.previous.write().unwrap_or_else(|e| e.into_inner()) = snapshot;
            drop(_publish);
            drop(old);
        })
    }
}

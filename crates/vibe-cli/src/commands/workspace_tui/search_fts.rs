//! Latest-only read-only F1 provider. Neither the UI nor the cache writer waits for SQLite.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{
    WorkspaceApp, repos,
    search_everywhere::{Category, Item, Target},
    search_worktrees::{Checkout, dir_item, normalize, usable},
    tui_store::{dir_meta_cache::DirMeta, workspace_db},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};
use vibe_wt::family::FamilyStore;

type SearchScope = Option<Category>;
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SearchGeneration {
    palette_session: u64,
    query_seq: u64,
    pub(super) query: String,
    scope: SearchScope,
    inventory_gen: u64,
    active_common_dir: Option<PathBuf>,
}
struct Request {
    generation: SearchGeneration,
    common_dirs: Vec<PathBuf>,
}
#[derive(Default)]
pub(super) struct Hits {
    pub(super) workspace: Vec<DirMeta>,
    pub(super) family: Vec<Checkout>,
}
pub(super) fn eligible(query: &str) -> bool {
    query.len() <= 4096
        && query.chars().take(3).count() == 3
        && query.chars().any(char::is_alphanumeric)
}
pub(super) fn lookup(db: Option<&Path>, query: &str, commons: &[PathBuf]) -> Hits {
    if !eligible(query) {
        return Hits::default();
    }
    let mut hits = Hits {
        workspace: db
            .map(|db| workspace_db::search_entries(db, query, 50))
            .unwrap_or_default(),
        ..Default::default()
    };
    for common in commons {
        for node in FamilyStore::new(common)
            .search_nodes(query, 50)
            .unwrap_or_default()
        {
            let path = Path::new(&node.path);
            if usable(path) {
                hits.family.push(Checkout {
                    common: normalize(common),
                    path: normalize(path),
                    family_id: Some(node.id),
                    branch: repos::safe_text(node.branch.as_deref().unwrap_or("detached")),
                    slot: Some(node.rainbow_slot),
                });
            }
        }
    }
    hits
}
type Mailbox = Arc<Mutex<Option<(Instant, Request)>>>;
pub(super) struct Worker {
    slot: Mailbox,
    replies: mpsc::Receiver<(SearchGeneration, Hits)>,
    stop: Arc<AtomicBool>,
    thread: Thread,
}
impl Worker {
    pub(super) fn start(db: Option<PathBuf>) -> Option<Self> {
        Self::with_backend(move |g, dirs| lookup(db.as_deref(), &g.query, dirs))
    }
    pub(super) fn with_backend(
        mut lookup: impl FnMut(&SearchGeneration, &[PathBuf]) -> Hits + Send + 'static,
    ) -> Option<Self> {
        let slot = Mailbox::default();
        let pending = slot.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (send, replies) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("palette-search".into())
            .spawn(move || {
                while !stopped.load(Ordering::Acquire) {
                    let Ok(mut slot) = pending.lock() else {
                        break;
                    };
                    let Some((deadline, _)) = slot.as_ref() else {
                        drop(slot);
                        thread::park();
                        continue;
                    };
                    let delay = deadline.saturating_duration_since(Instant::now());
                    if !delay.is_zero() {
                        drop(slot);
                        thread::park_timeout(delay);
                        continue;
                    }
                    let job = slot.take();
                    drop(slot);
                    if let Some((_, request)) = job {
                        let hits = lookup(&request.generation, &request.common_dirs);
                        if send.send((request.generation, hits)).is_err() {
                            break;
                        }
                    }
                }
            })
            .ok()?;
        Some(Self {
            slot,
            replies,
            stop,
            thread: worker.thread().clone(),
        })
    }
    fn schedule(&self, request: Option<Request>) -> bool {
        let Ok(mut slot) = self.slot.try_lock() else {
            return false;
        };
        *slot = request.map(|r| (Instant::now() + Duration::from_millis(40), r));
        drop(slot);
        self.thread.unpark();
        true
    }
    fn try_drain(&self) -> impl Iterator<Item = (SearchGeneration, Hits)> + '_ {
        self.replies.try_iter()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.thread.unpark();
    }
}
#[derive(Default)]
pub(super) struct Provider {
    pub(super) worker: Option<Worker>,
    scheduled: Option<SearchGeneration>,
    published: Option<(SearchGeneration, Hits)>,
}
impl WorkspaceApp {
    fn search_generation(&self) -> Option<SearchGeneration> {
        let state = &self.omni.search;
        (state.is_open() && eligible(&state.query)).then(|| SearchGeneration {
            palette_session: state.palette_session,
            query_seq: state.query_seq,
            query: state.query.clone(),
            scope: state.tabs.get(state.tab_idx).copied().flatten(),
            inventory_gen: self.inventory_gen,
            active_common_dir: self.worktrees.common_dir().map(|p| normalize(p)),
        })
    }
    pub(super) fn sync_fts(&mut self) -> bool {
        if self.search_fts.worker.is_none() {
            return false;
        }
        let current = self.search_generation();
        let mut changed = self
            .search_fts
            .published
            .as_ref()
            .is_some_and(|(g, _)| Some(g) != current.as_ref());
        if changed {
            self.search_fts.published = None;
        }
        let Some(worker) = &self.search_fts.worker else {
            return changed;
        };
        if current != self.search_fts.scheduled {
            let request = current.as_ref().map(|generation| {
                let mut common_dirs: Vec<_> =
                    generation.active_common_dir.clone().into_iter().collect();
                for (_, meta) in self.dir_cache.iter() {
                    if let Some(p) = meta.git_common_dir.as_deref().filter(|p| usable(p)) {
                        let common = normalize(p);
                        if !common_dirs.contains(&common) {
                            common_dirs.push(common);
                        }
                    }
                    if common_dirs.len() >= 4 + usize::from(generation.active_common_dir.is_some())
                    {
                        break;
                    }
                }
                Request {
                    generation: generation.clone(),
                    common_dirs,
                }
            });
            if worker.schedule(request) {
                self.search_fts.scheduled = current.clone();
            }
        }
        for (generation, hits) in worker.try_drain() {
            if Some(&generation) == current.as_ref() {
                self.search_fts.published = Some((generation, hits));
                changed = true;
            }
        }
        changed
    }
    pub(super) fn search_dir_meta(&self, path: &Path) -> Option<&DirMeta> {
        self.dir_cache
            .peek(path)
            .or_else(|| {
                self.dir_cache
                    .iter()
                    .find(|(p, _)| normalize(p) == path)
                    .map(|(_, m)| m)
            })
            .or_else(|| {
                let (_, hits) = self.search_fts.published.as_ref()?;
                hits.workspace.iter().find(|m| normalize(&m.path) == path)
            })
    }
    /// A lower-priority source may corroborate an identical hit, but cannot lend a
    /// stale branch match to the checkout which replaced it. DIR and WT are distinct.
    pub(super) fn checkout_search_items(&self, items: &mut Vec<Item>) -> Vec<Target> {
        let mut wts = BTreeMap::new();
        let mut dirs = BTreeMap::new();
        let active = self.worktrees.common_dir().map(|p| normalize(p));
        let hits = self.search_fts.published.as_ref().map(|(_, h)| h);
        for row in self.worktrees.checkouts() {
            insert(
                &mut wts,
                (row.common.clone(), row.path.clone()),
                row.item(),
                false,
            );
        }
        // Inventory supplies the entire membership of its common dir, even if empty.
        for row in hits.into_iter().flat_map(|h| &h.family) {
            if Some(&row.common) != active.as_ref() {
                insert(
                    &mut wts,
                    (row.common.clone(), row.path.clone()),
                    row.item(),
                    true,
                );
            } else if let Some((item, matched)) =
                wts.get_mut(&(row.common.clone(), row.path.clone()))
            {
                *matched |= *item == row.item();
            }
        }
        for (meta, db) in self.dir_cache.iter().map(|(_, m)| (m, false)).chain(
            hits.into_iter()
                .flat_map(|h| &h.workspace)
                .map(|m| (m, true)),
        ) {
            if !usable(&meta.path) {
                continue;
            }
            insert(&mut dirs, normalize(&meta.path), dir_item(meta), db);
            if let Some(row) = Checkout::cached(meta) {
                let key = (row.common.clone(), row.path.clone());
                if Some(&row.common) != active.as_ref() || wts.contains_key(&key) {
                    insert(&mut wts, key, row.item(), db);
                }
            }
        }
        let mut supplemental = Vec::new();
        for (item, db) in wts.into_values().chain(dirs.into_values()) {
            if db {
                supplemental.push(item.target.clone());
            }
            items.push(item);
        }
        supplemental
    }
}
fn insert<K: Ord>(rows: &mut BTreeMap<K, (Item, bool)>, key: K, item: Item, db: bool) {
    rows.entry(key)
        .and_modify(|(first, matched)| *matched |= db && *first == item)
        .or_insert((item, db));
}

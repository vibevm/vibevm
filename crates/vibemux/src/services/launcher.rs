//! Gallery snapshots. Only the background thread performs discovery or builds rows.
use std::{
    path::Path,
    sync::{Arc, mpsc},
    thread,
};
use vibe_app::{
    Index, LauncherCatalog, Storage, SystemCatalogCache, SystemLauncher, SystemScanEnv,
};

#[derive(Clone, Debug)]
pub enum Target {
    Installed,
    System(SystemLauncher),
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub name: String,
    pub terminal: bool,
    pub favorite: bool,
    pub last_started: Option<String>,
    pub target: Target,
}
/// Use as the installed provider, never on the UI thread.
pub fn installed(
    index: &Index,
    storage: &Storage,
    catalog: &LauncherCatalog,
    project: Option<&Path>,
) -> Vec<Entry> {
    vibe_app::launcher_listing_all(index, storage, catalog, project, true)
        .installations
        .into_iter()
        .flat_map(|app| app.launchers)
        .filter(|row| row.hidden_by.is_none())
        .map(|row| Entry {
            key: row.key,
            name: row.display_name,
            terminal: row.terminal,
            favorite: row.pinned.iter().any(|pin| {
                serde_json::to_value(pin)
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.eq_ignore_ascii_case("favorites")))
                    .unwrap_or(false)
            }),
            last_started: row.usage.last_started,
            target: Target::Installed,
        })
        .collect()
}

struct Snapshot {
    all: Arc<[Entry]>,
    terminal: Arc<[Entry]>,
}
impl Snapshot {
    fn build(cache: &SystemCatalogCache, mut rows: Vec<Entry>) -> Self {
        rows.extend(cache.snapshot_immediate().entries.iter().map(|s| Entry {
            key: s.key.clone(),
            name: s.name.clone(),
            terminal: s.terminal,
            favorite: false,
            last_started: None,
            target: Target::System(s.clone()),
        }));
        rows.sort_by(|a, b| {
            b.favorite
                .cmp(&a.favorite)
                .then_with(|| b.last_started.cmp(&a.last_started))
                .then_with(|| a.name.cmp(&b.name))
        });
        Self {
            terminal: rows.iter().filter(|r| r.terminal).cloned().collect(),
            all: rows.into(),
        }
    }
}

pub struct LauncherService {
    current: Snapshot,
    show_all: bool,
    pending: bool,
    request: mpsc::SyncSender<()>,
    updates: mpsc::Receiver<Snapshot>,
}
impl LauncherService {
    pub fn new(
        cache: SystemCatalogCache,
        env: SystemScanEnv,
        mut installed: impl FnMut() -> Vec<Entry> + Send + 'static,
    ) -> Self {
        let current = Snapshot::build(&cache, vec![]);
        let (request, requests) = mpsc::sync_channel(1);
        let (publish, updates) = mpsc::channel();
        thread::spawn(move || {
            while requests.recv().is_ok() {
                let scan = cache.refresh_in_background(env.clone());
                let rows = installed();
                let _ = scan.join();
                if publish.send(Snapshot::build(&cache, rows)).is_err() {
                    break;
                }
            }
        });
        Self {
            current,
            show_all: false,
            pending: false,
            request,
            updates,
        }
    }
    pub fn open_launch_gallery(&mut self) -> Arc<[Entry]> {
        if !self.pending {
            self.pending = self.request.try_send(()).is_ok();
        }
        self.rows()
    }
    /// Call on UI ticks; redraw the open gallery when true.
    pub fn poll_refresh(&mut self) -> bool {
        if let Ok(snapshot) = self.updates.try_recv() {
            self.current = snapshot;
            self.pending = false;
            true
        } else {
            false
        }
    }
    pub fn toggle_show_all(&mut self) {
        self.show_all = !self.show_all;
    }
    pub fn rows(&self) -> Arc<[Entry]> {
        if self.show_all {
            self.current.all.clone()
        } else {
            self.current.terminal.clone()
        }
    }
}

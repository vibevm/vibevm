#![deny(unsafe_code)]
//! Gallery snapshots. Only the background thread performs discovery or builds rows.
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, mpsc},
    thread,
};
use vibe_app::{
    Index, LauncherCatalog, LauncherChange, PinTarget, SettingsRoot, Storage, SystemCatalogCache,
    SystemLauncher, SystemOrigin, SystemScanEnv,
};

#[derive(Clone, Debug)]
pub enum Target {
    Installed,
    InstalledTui,
    Managed { executable: String, tui: bool },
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
impl Entry {
    pub fn path_command(&self) -> bool {
        matches!(&self.target, Target::System(s) if s.origin == SystemOrigin::PathCommand && !s.terminal)
    }
    pub fn is_tui(&self) -> bool {
        match &self.target {
            Target::InstalledTui => true,
            Target::Managed { tui, .. } => *tui,
            Target::Installed => false,
            Target::System(s) => s.terminal,
        }
    }
}
/// Use as the installed provider, never on the UI thread.
pub fn installed(
    index: &Index,
    storage: &Storage,
    catalog: &LauncherCatalog,
    project: Option<&Path>,
) -> Vec<Entry> {
    vibe_app::launcher_listing_all_with_system(index, storage, catalog, project, true, None)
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
            target: Target::Managed {
                executable: row
                    .executable
                    .resolved
                    .or(row.executable.template)
                    .unwrap_or_default(),
                tui: serde_json::to_value(row.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.eq_ignore_ascii_case("tui")))
                    .unwrap_or(false),
            },
        })
        .collect()
}

fn normalized(name: &str) -> String {
    let name = name
        .trim()
        .trim_start_matches("command:")
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    for suffix in [".exe", ".com", ".cmd", ".bat", ".app", ".sh"] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return stem.into();
        }
    }
    name
}
struct Snapshot {
    all: Arc<[Entry]>,
    terminal: Arc<[Entry]>,
}
impl Snapshot {
    fn build(
        cache: &SystemCatalogCache,
        mut rows: Vec<Entry>,
        catalog: Option<&LauncherCatalog>,
    ) -> Self {
        let mut managed = std::collections::HashSet::new();
        for row in &rows {
            if matches!(row.target, Target::System(_)) {
                continue;
            }
            managed.insert(normalized(&row.name));
            if let Target::Managed { executable, .. } = &row.target {
                managed.insert(normalized(executable));
            }
        }
        managed.remove("");
        let usage = catalog.and_then(|c| vibe_app::Usage::load(&SettingsRoot::new(c.home())).ok());
        let layer = catalog.map(LauncherCatalog::layer);
        rows.extend(
            cache
                .snapshot_immediate()
                .entries
                .iter()
                .filter(|s| {
                    !managed.contains(&normalized(&s.name))
                        && !managed.contains(&normalized(&s.executable.to_string_lossy()))
                        && !layer
                            .and_then(|l| l.launcher(&s.key))
                            .is_some_and(|l| l.hidden)
                })
                .map(|s| Entry {
                    key: s.key.clone(),
                    name: s.name.clone(),
                    terminal: s.terminal,
                    favorite: layer.is_some_and(|l| l.pins.favorites.contains(&s.key)),
                    last_started: usage.as_ref().and_then(|u| u.of(&s.key).last_started),
                    target: Target::System(s.clone()),
                }),
        );
        Self::sorted(rows)
    }
    fn sorted(mut rows: Vec<Entry>) -> Self {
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

#[derive(Clone, Copy)]
pub enum Edit {
    Favorite(bool),
    Hide,
}

pub struct LauncherService {
    root: Option<SettingsRoot>,
    edits: HashMap<String, Edit>,
    starts: HashMap<String, String>,
    current: Snapshot,
    pub(crate) show_all: bool,
    pending: bool,
    request: mpsc::SyncSender<()>,
    updates: mpsc::Receiver<Snapshot>,
}
impl LauncherService {
    pub fn new(
        cache: SystemCatalogCache,
        env: SystemScanEnv,
        installed: impl FnMut() -> Vec<Entry> + Send + 'static,
    ) -> Self {
        Self::with_root(cache, env, installed, None)
    }
    pub fn with_root(
        cache: SystemCatalogCache,
        env: SystemScanEnv,
        mut installed: impl FnMut() -> Vec<Entry> + Send + 'static,
        root: Option<SettingsRoot>,
    ) -> Self {
        let current = Snapshot::build(&cache, vec![], None);
        let (request, requests) = mpsc::sync_channel(1);
        let (publish, updates) = mpsc::channel();
        let settings = root.clone();
        thread::spawn(move || {
            while requests.recv().is_ok() {
                let scan = cache.refresh_in_background(env.clone());
                let rows = installed();
                let _ = scan.join();
                let catalog = settings
                    .as_ref()
                    .and_then(|root| LauncherCatalog::load(root).ok());
                let snapshot = Snapshot::build(&cache, rows, catalog.as_ref());
                if publish.send(snapshot).is_err() {
                    break;
                }
            }
        });
        Self {
            root,
            edits: HashMap::new(),
            starts: HashMap::new(),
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
            self.apply_edits();
            if self.root.is_some() {
                self.edits.clear();
            }
            self.pending = false;
            true
        } else {
            false
        }
    }
    // Retain session edits across scans, including a refresh already in flight.
    fn apply_edits(&mut self) {
        if self.edits.is_empty() && self.starts.is_empty() {
            return;
        }
        let mut rows = self.current.all.to_vec();
        rows.retain_mut(|row| {
            if let Some(stamp) = self.starts.get(&row.key)
                && row.last_started.as_ref() < Some(stamp)
            {
                row.last_started = Some(stamp.clone());
            }
            match self.edits.get(&row.key) {
                Some(Edit::Hide) => return false,
                Some(Edit::Favorite(pin)) => row.favorite = *pin,
                None => (),
            }
            true
        });
        self.current = Snapshot::sorted(rows);
    }
    pub fn record_launch(&mut self, key: &str) {
        let stamp = self
            .root
            .as_ref()
            .and_then(|root| vibe_app::Usage::record_start(root, key).ok())
            .and_then(|u| u.last_started)
            .unwrap_or_else(|| {
                utc_stamp(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                )
            });
        self.starts.insert(key.into(), stamp);
        self.apply_edits();
    }
    pub fn edit(&mut self, key: String, edit: Edit) -> Result<(), vibe_app::AppError> {
        if let Some(root) = &self.root {
            match edit {
                Edit::Favorite(true) => vibe_app::app_pin(root, &key, PinTarget::Favorites)?,
                Edit::Favorite(false) => vibe_app::app_unpin(root, &key, PinTarget::Favorites)?,
                Edit::Hide => vibe_app::launcher_override(root, &key, LauncherChange::Hide)?,
            };
        }
        self.edits.insert(key, edit);
        self.apply_edits();
        if self.root.is_some() && !self.pending {
            self.edits.clear();
        }
        Ok(())
    }
    pub fn hidden_graphical_count(&self) -> usize {
        if self.show_all {
            0
        } else {
            self.current
                .all
                .iter()
                .filter(|r| !r.terminal && !r.path_command())
                .count()
        }
    }
    pub fn toggle_show_all(&mut self) {
        self.show_all = !self.show_all;
    }
    pub(crate) fn all(&self) -> Arc<[Entry]> {
        self.current.all.clone()
    }
    pub fn rows(&self) -> Arc<[Entry]> {
        if self.show_all {
            self.current.all.clone()
        } else {
            self.current.terminal.clone()
        }
    }
}

// Usage records are UTC, at second precision (or date-only for older entries).
fn utc_stamp(seconds: u64) -> String {
    let mut days = seconds / 86400;
    let mut year = 1970;
    let leap = loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let length = 365 + u64::from(leap);
        if days < length {
            break leap;
        }
        days -= length;
        year += 1;
    };
    let mut month = 1;
    for length in [
        31,
        28 + u64::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < length {
            break;
        }
        month += 1;
        days -= length;
    }
    format!(
        "{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z",
        days + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}
#[test]
fn utc_roundtrip() {
    for t in [0, 951782400, 1709251199, 4107542400] {
        assert_eq!(started_seconds(&utc_stamp(t)), Some(t));
    }
}
fn started_seconds(stamp: &str) -> Option<u64> {
    let mut fields = stamp
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u64>().ok());
    let year = fields.next()??;
    let month = fields.next()??;
    let day = fields.next()??;
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let leap = |y: u64| y / 4 - y / 100 + y / 400;
    let days = (year - 1970) * 365 + leap(year - 1) - leap(1969)
        + [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][month as usize - 1]
        + day
        - 1
        + u64::from(month > 2 && leap(year) > leap(year - 1));
    let mut seconds = days * 86400;
    for factor in [3600, 60, 1] {
        seconds += fields.next().flatten().unwrap_or(0).min(59) * factor;
    }
    Some(seconds)
}
pub fn recent_label(stamp: &str, desktop: usize, l: vibe_tui_kit::UiLang) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let age = now.saturating_sub(started_seconds(stamp).unwrap_or(now));
    let relative = match age {
        0..60 => l.tr("just now", "только что").to_owned(),
        60..3600 => format!("{} {}", age / 60, l.tr("min ago", "мин назад")),
        3600..86400 => format!("{} {}", age / 3600, l.tr("h ago", "ч назад")),
        _ => format!("{} {}", age / 86400, l.tr("d ago", "дн. назад")),
    };
    format!("{} {desktop} · {relative}", l.tr("desktop", "стол"))
}

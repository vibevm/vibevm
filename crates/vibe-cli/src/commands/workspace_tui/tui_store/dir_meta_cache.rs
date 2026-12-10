//! Advisory metadata only; never use cache hits to authorize filesystem operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{MAX_BYTES, TuiStoreLayout};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};
pub(super) const LIMIT: usize = 1024;
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DirMeta {
    #[serde(skip)]
    pub(in crate::commands::workspace_tui) snapshot: u64,
    pub path: PathBuf,
    pub vibe_coord: Option<String>,
    pub vibe_kind: Option<String>,
    pub git_common_dir: Option<PathBuf>,
    pub family_id: Option<String>,
    pub parent_family_id: Option<String>,
    pub worktree_branch: Option<String>,
    pub is_primary_worktree: bool,
    pub rainbow_slot: Option<u64>,
    pub wt_slot: Option<u64>,
    pub dirty_summary: Option<usize>,
    pub ahead_behind: Option<(u64, u64)>,
    pub lock_holder_count: Option<usize>,
    pub probed_at_unix_ms: u64,
    #[serde(default)]
    pub disk_bytes: Option<u64>,
    pub dir_mtime_ms: Option<u64>,
}
#[derive(Serialize, Deserialize)]
struct Document {
    schema: u8,
    entries: VecDeque<DirMeta>,
}
#[derive(Default)]
pub(crate) struct DirMetaCache {
    entries: VecDeque<DirMeta>,
    sizes: VecDeque<usize>,
    bytes: usize,
}
impl DirMetaCache {
    pub fn load(layout: &TuiStoreLayout) -> Self {
        let mut cache = Self::default();
        let Some(doc) = layout
            .read_bytes(&layout.root().join("dir_meta_cache.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Document>(&b).ok())
            .filter(|d| d.schema == 1 && d.entries.len() <= LIMIT)
        else {
            return cache;
        };
        for row in doc.entries {
            cache.insert(row)
        }
        cache
    }
    pub fn save(&self, layout: &TuiStoreLayout) -> std::io::Result<()> {
        #[derive(Serialize)]
        struct Borrowed<'a> {
            schema: u8,
            entries: &'a VecDeque<DirMeta>,
        }
        let bytes = serde_json::to_vec(&Borrowed {
            schema: 1,
            entries: &self.entries,
        })?;
        layout.write_bytes(&layout.root().join("dir_meta_cache.json"), &bytes)
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&PathBuf, &DirMeta)> {
        self.entries.iter().map(|row| (&row.path, row))
    }
    pub(crate) fn peek(&self, path: &Path) -> Option<&DirMeta> {
        self.entries.iter().find(|row| row.path == path)
    }
    pub fn get(&mut self, path: &Path) -> Option<&DirMeta> {
        let i = self.entries.iter().position(|v| v.path == path)?;
        let row = self.entries.remove(i)?;
        let size = self.sizes.remove(i)?;
        self.entries.push_back(row);
        self.sizes.push_back(size);
        self.entries.back()
    }
    pub(crate) fn apply_remote(&mut self, rows: Vec<DirMeta>) {
        for row in rows {
            // A stale snapshot must not invalidate an in-flight local status probe.
            if self.peek(&row.path).is_some_and(|local| {
                local.snapshot != 0 && local.probed_at_unix_ms >= row.probed_at_unix_ms
            }) {
                continue;
            }
            self.insert(row);
        }
    }
    pub fn insert(&mut self, row: DirMeta) {
        let Ok(data) = serde_json::to_vec(&row) else {
            return;
        };
        let n = data.len() + 1;
        if n + 32 > MAX_BYTES {
            return;
        }
        if let Some(i) = self.entries.iter().position(|v| v.path == row.path) {
            self.entries.remove(i);
            self.bytes -= self.sizes.remove(i).unwrap_or_default()
        }
        while self.bytes + n + 32 > MAX_BYTES || self.entries.len() >= LIMIT {
            self.entries.pop_front();
            self.bytes -= self.sizes.pop_front().unwrap_or_default()
        }
        self.bytes += n;
        self.sizes.push_back(n);
        self.entries.push_back(row)
    }
}

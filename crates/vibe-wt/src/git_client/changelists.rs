//! Durable per-place changelists; callers holding shelves lock acquire this lock second.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    changelist_io::{check, options},
    invalid, relative,
};
use crate::{WtError, WtResult};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// Permanent fallback list.
/// ```
/// assert_eq!(vibe_wt::git_client::DEFAULT_CHANGELIST_ID, "default");
/// ```
pub const DEFAULT_CHANGELIST_ID: &str = "default";
/// Named ownership of dirty paths.
/// ```
/// let _: Option<vibe_wt::git_client::Changelist> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changelist {
    pub id: String,
    pub name: String,
    pub paths: Vec<String>,
}
/// Current place layout.
/// ```
/// let _: Option<vibe_wt::git_client::PlaceChangelists> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceChangelists {
    pub active_id: String,
    pub lists: Vec<Changelist>,
}
/// Layout preserved with shelf payloads.
/// ```
/// let _: Option<vibe_wt::git_client::ShelfChangelistSnapshot> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelfChangelistSnapshot {
    pub active_id: String,
    pub lists: Vec<Changelist>,
}
impl Default for PlaceChangelists {
    fn default() -> Self {
        Self {
            active_id: DEFAULT_CHANGELIST_ID.into(),
            lists: vec![Changelist {
                id: DEFAULT_CHANGELIST_ID.into(),
                name: "Default".into(),
                paths: vec![],
            }],
        }
    }
}
fn validate(active: &str, lists: &[Changelist]) -> WtResult<()> {
    let mut ids = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for l in lists {
        if l.id.trim().is_empty() || !ids.insert(l.id.as_str()) {
            return Err(invalid("invalid or duplicate changelist ID"));
        }
        for p in &l.paths {
            relative(p)?;
            if !paths.insert(p) {
                return Err(invalid("duplicate changelist path"));
            }
        }
    }
    if !ids.contains(DEFAULT_CHANGELIST_ID) || !ids.contains(active) {
        return Err(invalid("missing default or active changelist"));
    }
    Ok(())
}
fn snapshot(p: &PlaceChangelists) -> Option<ShelfChangelistSnapshot> {
    (p.lists.len() != 1 || p.active_id != DEFAULT_CHANGELIST_ID).then(|| ShelfChangelistSnapshot {
        active_id: p.active_id.clone(),
        lists: p.lists.clone(),
    })
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    revision: u64,
    places: BTreeMap<String, PlaceChangelists>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            schema: 1,
            revision: 0,
            places: BTreeMap::new(),
        }
    }
}
/// Store shared by linked worktrees.
/// ```
/// let _ = vibe_wt::git_client::ChangelistStore::new("/repo/.git");
/// ```
pub struct ChangelistStore {
    common_dir: PathBuf,
}
impl ChangelistStore {
    /// Bind without creating state.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::new("/repo/.git");
    /// ```
    pub fn new(common_dir: impl Into<PathBuf>) -> Self {
        Self {
            common_dir: common_dir.into(),
        }
    }
    fn dir(&self) -> PathBuf {
        self.common_dir.join("vwt")
    }
    fn read(&self) -> WtResult<Document> {
        let p = self.dir().join("changelists.json");
        if !check(&self.dir(), true)? || !check(&p, false)? {
            return Ok(Document::default());
        }
        let mut f = options()
            .read(true)
            .open(&p)
            .map_err(|e| WtError::io(&p, e))?;
        if !f.metadata().map_err(|e| WtError::io(&p, e))?.is_file() {
            return Err(invalid("unsafe changelists file"));
        }
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).map_err(|e| WtError::io(&p, e))?;
        let d: Document = serde_json::from_slice(&bytes).map_err(invalid)?;
        if d.schema != 1 {
            return Err(invalid("unsupported changelists schema"));
        }
        for p in d.places.values() {
            validate(&p.active_id, &p.lists)?;
        }
        Ok(d)
    }
    fn change<T>(&self, edit: impl FnOnce(&mut Document) -> WtResult<T>) -> WtResult<T> {
        let _lock = super::changelist_io::acquire(&self.dir())?;
        let before = self.read()?;
        let mut after = before.clone();
        let result = edit(&mut after)?;
        if before != after {
            for p in after.places.values() {
                validate(&p.active_id, &p.lists)?;
            }
            after.revision = before
                .revision
                .checked_add(1)
                .ok_or_else(|| invalid("changelists revision exhausted"))?;
            let dir = self.dir();
            let path = dir.join("changelists.json");
            check(&path, false)?;
            let mut tmp =
                tempfile::NamedTempFile::new_in(&dir).map_err(|e| WtError::io(&dir, e))?;
            tmp.write_all(&serde_json::to_vec(&after).map_err(invalid)?)
                .and_then(|_| tmp.as_file().sync_all())
                .map_err(|e| WtError::io(tmp.path(), e))?;
            tmp.persist(&path)
                .map_err(|e| WtError::io(&path, e.error))?;
            #[cfg(unix)]
            File::open(&dir)
                .and_then(|f| f.sync_all())
                .map_err(|e| WtError::io(&dir, e))?;
        }
        Ok(result)
    }
    /// Read without creating either data or lock files.
    /// ```
    /// let d = tempfile::tempdir().unwrap();
    /// assert_eq!(vibe_wt::git_client::ChangelistStore::new(d.path()).read_place("p").unwrap().active_id, "default");
    /// ```
    pub fn read_place(&self, place_id: &str) -> WtResult<PlaceChangelists> {
        Ok(self.read()?.places.remove(place_id).unwrap_or_default())
    }
    /// Reconcile dirty paths with current assignments.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::reconcile_place;
    /// ```
    pub fn reconcile_place(
        &self,
        place_id: &str,
        live_dirty_paths: &[String],
    ) -> WtResult<PlaceChangelists> {
        for p in live_dirty_paths {
            relative(p)?;
        }
        self.change(|d| {
            let before = d.places.get(place_id).cloned().unwrap_or_default();
            let mut p = before.clone();
            let live: BTreeSet<_> = live_dirty_paths.iter().cloned().collect();
            let mut seen = BTreeSet::new();
            for l in &mut p.lists {
                l.paths
                    .retain(|p| live.contains(p) && seen.insert(p.clone()));
                l.paths.sort();
            }
            let active = p
                .lists
                .iter_mut()
                .find(|l| l.id == p.active_id)
                .ok_or_else(|| invalid("missing active list"))?;
            active.paths.extend(live.difference(&seen).cloned());
            active.paths.sort();
            if p != before {
                d.places.insert(place_id.into(), p.clone());
            }
            Ok(p)
        })
    }
    /// Create a uniquely named list.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::create;
    /// ```
    pub fn create(&self, place_id: &str, name: &str) -> WtResult<Changelist> {
        self.change(|d| {
            let p = d.places.entry(place_id.into()).or_default();
            let name = name.trim();
            valid_name(p, name, None)?;
            let slug: String = name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let base = format!("cl-{}", slug.trim_matches('-'));
            let mut id = base.clone();
            let mut n = 2;
            while p.lists.iter().any(|l| l.id == id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            let l = Changelist {
                id,
                name: name.into(),
                paths: vec![],
            };
            p.lists.push(l.clone());
            Ok(l)
        })
    }
    /// Rename a non-default list.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::rename;
    /// ```
    pub fn rename(&self, place_id: &str, id: &str, new_name: &str) -> WtResult<()> {
        if id == DEFAULT_CHANGELIST_ID {
            return Err(invalid("cannot rename default"));
        }
        self.change(|d| {
            let p = d.places.entry(place_id.into()).or_default();
            valid_name(p, new_name.trim(), Some(id))?;
            list_mut(p, id)?.name = new_name.trim().into();
            Ok(())
        })
    }
    /// Delete a list, preserving its paths in default.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::delete;
    /// ```
    pub fn delete(&self, place_id: &str, id: &str) -> WtResult<()> {
        if id == DEFAULT_CHANGELIST_ID {
            return Err(invalid("cannot delete default"));
        }
        self.change(|d| {
            let p = d.places.entry(place_id.into()).or_default();
            let i = p
                .lists
                .iter()
                .position(|l| l.id == id)
                .ok_or_else(|| invalid("unknown changelist"))?;
            let removed = p.lists.remove(i);
            let default = list_mut(p, DEFAULT_CHANGELIST_ID)?;
            default.paths.extend(removed.paths);
            default.paths.sort();
            default.paths.dedup();
            if p.active_id == id {
                p.active_id = DEFAULT_CHANGELIST_ID.into();
            }
            Ok(())
        })
    }
    /// Choose the list receiving newly dirty paths.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::set_active;
    /// ```
    pub fn set_active(&self, place_id: &str, id: &str) -> WtResult<()> {
        self.change(|d| {
            let p = d.places.entry(place_id.into()).or_default();
            list_mut(p, id)?;
            p.active_id = id.into();
            Ok(())
        })
    }
    /// Transfer paths between lists atomically.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::move_paths;
    /// ```
    pub fn move_paths(&self, place_id: &str, target_id: &str, paths: &[String]) -> WtResult<()> {
        for p in paths {
            relative(p)?;
        }
        self.change(|d| {
            let p = d.places.entry(place_id.into()).or_default();
            list_mut(p, target_id)?;
            for l in &mut p.lists {
                l.paths.retain(|p| !paths.contains(p));
            }
            let target = list_mut(p, target_id)?;
            target.paths.extend_from_slice(paths);
            target.paths.sort();
            target.paths.dedup();
            Ok(())
        })
    }
    /// Capture a custom layout, omitting implicit default state.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::snapshot_place;
    /// ```
    pub fn snapshot_place(&self, place_id: &str) -> WtResult<Option<ShelfChangelistSnapshot>> {
        Ok(snapshot(&self.read_place(place_id)?))
    }
    pub(crate) fn snapshot_place_with_rev(
        &self,
        place_id: &str,
    ) -> WtResult<(u64, Option<ShelfChangelistSnapshot>)> {
        let _lock = super::changelist_io::acquire(&self.dir())?;
        let d = self.read()?;
        Ok((d.revision, d.places.get(place_id).and_then(snapshot)))
    }
    pub(crate) fn clear_place_checked(
        &self,
        place_id: &str,
        expected_rev: Option<u64>,
        expected_snapshot: Option<&ShelfChangelistSnapshot>,
    ) -> WtResult<()> {
        self.change(|d| {
            let current = d.places.get(place_id).and_then(snapshot);
            if current.is_none() {
                return Ok(());
            }
            if expected_rev != Some(d.revision) && current.as_ref() != expected_snapshot {
                return Err(invalid("changelists semantic drift during shelf capture"));
            }
            d.places.remove(place_id);
            Ok(())
        })
    }
    /// Restore a validated saved layout.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::restore_place_snapshot;
    /// ```
    pub fn restore_place_snapshot(
        &self,
        place_id: &str,
        snapshot: &ShelfChangelistSnapshot,
    ) -> WtResult<()> {
        validate(&snapshot.active_id, &snapshot.lists)?;
        self.change(|d| {
            d.places.insert(
                place_id.into(),
                PlaceChangelists {
                    active_id: snapshot.active_id.clone(),
                    lists: snapshot.lists.clone(),
                },
            );
            Ok(())
        })
    }
    /// Remove one place's stored layout.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::clear_place;
    /// ```
    pub fn clear_place(&self, place_id: &str) -> WtResult<()> {
        self.change(|d| {
            d.places.remove(place_id);
            Ok(())
        })
    }
}
fn list_mut<'a>(p: &'a mut PlaceChangelists, id: &str) -> WtResult<&'a mut Changelist> {
    p.lists
        .iter_mut()
        .find(|l| l.id == id)
        .ok_or_else(|| invalid("unknown changelist"))
}
fn valid_name(p: &PlaceChangelists, name: &str, exclude: Option<&str>) -> WtResult<()> {
    if name.is_empty()
        || p.lists
            .iter()
            .any(|l| Some(l.id.as_str()) != exclude && l.name.to_lowercase() == name.to_lowercase())
    {
        return Err(invalid("empty or duplicate changelist name"));
    }
    Ok(())
}
pub(crate) fn restore_from_shelf_if_present(
    common_dir: &Path,
    shelves: &crate::ShelfStore,
    shelf_id: &str,
    place_id: &str,
) -> WtResult<()> {
    if let Some(snap) = shelves.read_manifest(shelf_id)?.changelists {
        ChangelistStore::new(common_dir).restore_place_snapshot(place_id, &snap)?;
    }
    Ok(())
}

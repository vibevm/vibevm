#![deny(unsafe_code)]
//! Durable per-place changelists; callers holding shelves lock acquire this lock second.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    changelist_io::{check, options},
    relative,
};
use crate::{WtError, WtResult};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "changelist".into(),
        reason: reason.to_string(),
    }
}

/// Permanent fallback list.
/// ```
/// assert_eq!(vibe_wt::git_client::DEFAULT_CHANGELIST_ID, "default");
/// ```
pub const DEFAULT_CHANGELIST_ID: &str = "default";
mod model;
mod movement;
pub use movement::{MoveOutcome, move_to_changelist};
pub(crate) use movement::{inspect_lists, refresh_lists};
mod reconcile;
mod storage;
use super::hunk_key::HunkKey;
pub use model::*;
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    revision: u64,
    #[serde(deserialize_with = "storage::unique_places")]
    places: BTreeMap<String, PlaceChangelists>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            schema: 2,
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
        self.reconcile_locked(place_id, live_dirty_paths, None)
    }
    /// Create a uniquely named list.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::create;
    /// ```
    pub fn create(&self, place_id: &str, name: &str) -> WtResult<Changelist> {
        self.change(|d| d.places.entry(place_id.into()).or_default().create(name))
    }
    /// Rename a non-default list.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::rename;
    /// ```
    pub fn rename(&self, place_id: &str, id: &str, new_name: &str) -> WtResult<()> {
        self.change(|d| {
            d.places
                .entry(place_id.into())
                .or_default()
                .rename(id, new_name)
        })
    }
    /// Delete a list, preserving its paths in default.
    /// ```
    /// let _ = vibe_wt::git_client::ChangelistStore::delete;
    /// ```
    pub fn delete(&self, place_id: &str, id: &str) -> WtResult<()> {
        self.change(|d| d.places.entry(place_id.into()).or_default().delete(id))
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
            d.places
                .entry(place_id.into())
                .or_default()
                .move_paths(target_id, paths)
        })
    }
    /// Change only the selection, rejecting stale UI snapshots.
    pub fn set_selection_checked(
        &self,
        place_id: &str,
        expected_revision: u64,
        selection: Selection,
    ) -> WtResult<u64> {
        self.change(|d| {
            let p = d.places.get(place_id).cloned().unwrap_or_default();
            if p.revision != expected_revision {
                return Err(invalid("stale changelist revision"));
            }
            if p.selection == selection {
                return Ok(p.revision);
            }
            d.places.entry(place_id.into()).or_default().selection = selection;
            expected_revision
                .checked_add(1)
                .ok_or_else(|| invalid("place revision exhausted"))
        })
    }
    pub(crate) fn publish_projection(
        &self,
        id: &str,
        root: &Path,
        before: &PlaceChangelists,
        mut place: PlaceChangelists,
    ) -> WtResult<PlaceChangelists> {
        self.change(|d| {
            let key = super::place_id::legacy_place_key(d.places.keys(), id, root)?
                .unwrap_or_else(|| id.into());
            if d.places.get(&key).cloned().unwrap_or_default() != *before {
                return Err(invalid("stale changelist revision"));
            }
            if &place != before || key != id {
                d.places.remove(&key);
                if key == id || place.revision == 0 {
                    place.revision = place
                        .revision
                        .checked_add(1)
                        .ok_or_else(|| invalid("place revision exhausted"))?;
                }
                d.places.insert(id.into(), place.clone());
            }
            Ok(place)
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
        snapshot.validate()?;
        self.change(|d| {
            d.places.insert(place_id.into(), snapshot.place.clone());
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
        || is_reserved_default_name(name)
        || p.lists.iter().any(|l| {
            Some(l.id.as_str()) != exclude
                && (l.name.trim().to_lowercase() == name.to_lowercase() || l.id == name)
        })
    {
        return Err(invalid("empty, reserved or duplicate changelist name"));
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
impl PlaceChangelists {
    pub(crate) fn create(&mut self, name: &str) -> WtResult<Changelist> {
        let p = self;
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
        while p
            .lists
            .iter()
            .any(|l| l.id == id || l.name.to_lowercase() == id)
        {
            id = format!("{base}-{n}");
            n += 1;
        }
        let l = Changelist {
            id,
            name: name.into(),
            ..Default::default()
        };
        p.lists.push(l.clone());
        Ok(l)
    }
    pub(crate) fn rename(&mut self, id: &str, new_name: &str) -> WtResult<()> {
        if id == DEFAULT_CHANGELIST_ID {
            return Err(invalid("cannot rename default"));
        }
        let p = self;
        valid_name(p, new_name.trim(), Some(id))?;
        list_mut(p, id)?.name = new_name.trim().into();
        Ok(())
    }
    pub(crate) fn delete(&mut self, id: &str) -> WtResult<()> {
        if id == DEFAULT_CHANGELIST_ID {
            return Err(invalid("cannot delete default"));
        }
        let p = self;
        let i = p
            .lists
            .iter()
            .position(|l| l.id == id)
            .ok_or_else(|| invalid("unknown changelist"))?;
        let removed = p.lists.remove(i);
        let default = list_mut(p, DEFAULT_CHANGELIST_ID)?;
        default.paths.extend(removed.paths);
        default.hunks.extend(removed.hunks);
        default.paths.sort();
        default.paths.dedup();
        if p.active_id == id {
            p.active_id = DEFAULT_CHANGELIST_ID.into();
        }
        Ok(())
    }
    pub(crate) fn move_paths(&mut self, target_id: &str, paths: &[String]) -> WtResult<()> {
        let p = self;
        list_mut(p, target_id)?;
        for l in &mut p.lists {
            l.paths.retain(|p| !paths.contains(p));
            l.hunks
                .retain(|k| !paths.iter().any(|p| p.as_bytes() == k.path));
        }
        let target = list_mut(p, target_id)?;
        target.paths.extend_from_slice(paths);
        target.paths.sort();
        target.paths.dedup();
        Ok(())
    }
}

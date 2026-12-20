#![deny(unsafe_code)]
use super::*;
use std::collections::{HashMap, HashSet};

fn anchor(key: &HunkKey) -> Anchor {
    Anchor {
        key: key.clone(),
        variants: vec![],
        mode: None,
    }
}
fn overlap(a: &HunkKey, b: &HunkKey) -> bool {
    if a.old_len == 0 || b.old_len == 0 {
        a.old_len == b.old_len && a.old_start0 == b.old_start0
    } else {
        a.old_start0 < b.old_start0 + b.old_len && b.old_start0 < a.old_start0 + a.old_len
    }
}
impl PlaceChangelists {
    pub(crate) fn reconcile(&mut self, paths: &[String], keys: &[HunkKey]) -> WtResult<()> {
        let mut live = BTreeSet::new();
        for path in paths {
            relative(path)?;
            live.insert(path.clone());
        }
        let mut split = HashSet::new();
        let mut unique = HashSet::new();
        for k in keys {
            k.validate()?;
            split.insert(k.path.as_slice());
            if !unique.insert(k) {
                return Err(invalid("duplicate live hunk"));
            }
        }
        let active = self
            .lists
            .iter()
            .position(|l| l.id == self.active_id)
            .ok_or_else(|| invalid("missing active list"))?;
        let mut files = HashMap::new();
        let mut owners = HashMap::new();
        for (i, l) in self.lists.iter_mut().enumerate() {
            for path in l.paths.drain(..) {
                files.insert(path.into_bytes(), i);
            }
            for key in l.hunks.drain(..) {
                owners.insert(key, i);
            }
        }
        let mut anchors = HashMap::new();
        for a in self.anchors.drain(..) {
            if let Some(i) = files.get(&a.key.path) {
                owners.insert(a.key.clone(), *i);
            }
            anchors.insert(a.key.clone(), a);
        }
        let mut prior: HashMap<_, Vec<_>> = HashMap::new();
        for (key, i) in &owners {
            prior
                .entry(key.path.as_slice())
                .or_default()
                .push((key, *i));
        }
        for path in &live {
            if split.contains(path.as_bytes()) {
                continue;
            }
            let i = files.get(path.as_bytes()).copied().unwrap_or_else(|| {
                if prior.contains_key(path.as_bytes()) {
                    self.notices.push(format!(
                        "{path}: hunk baseline unavailable; assigned to {}",
                        self.active_id
                    ));
                }
                active
            });
            self.lists[i].paths.push(path.clone());
        }
        for key in keys {
            let i = if let Some(i) = owners.get(key) {
                *i
            } else if let Some(old) = prior.get(key.path.as_slice()) {
                let mut candidates = old
                    .iter()
                    .filter(|(k, _)| k.base == key.base && overlap(k, key));
                match (candidates.next(), candidates.next()) {
                    (Some((_, i)), None) => *i,
                    (Some((_, i)), Some((_, j))) if i == j && candidates.all(|(_, n)| n == i) => *i,
                    (None, None) if old.iter().all(|(k, _)| k.base == key.base) => active,
                    _ => {
                        self.notices.push(format!(
                            "{} @{}: ambiguous or changed base; assigned to {}",
                            String::from_utf8_lossy(&key.path),
                            key.old_start0,
                            self.active_id
                        ));
                        active
                    }
                }
            } else {
                files.get(&key.path).copied().unwrap_or(active)
            };
            self.lists[i].hunks.push(key.clone());
            self.anchors
                .push(anchors.remove(key).unwrap_or_else(|| anchor(key)));
        }
        self.selection
            .included
            .retain(|m| unique.contains(&m.anchor));
        self.selection
            .excluded
            .retain(|m| unique.contains(&m.anchor));
        self.ignored_conflicts
            .retain(|p| live.contains(p) || split.contains(p.as_bytes()));
        Ok(())
    }
}
impl ChangelistStore {
    /// A complete live snapshot, including staged-only hunks.
    pub fn reconcile_place_after_write(
        &self,
        place_id: &str,
        live_paths: &[String],
        live_hunks: &[HunkKey],
    ) -> WtResult<PlaceChangelists> {
        self.reconcile_locked(place_id, live_paths, Some(live_hunks))
    }
    pub(super) fn reconcile_locked(
        &self,
        place_id: &str,
        live_paths: &[String],
        keys: Option<&[HunkKey]>,
    ) -> WtResult<PlaceChangelists> {
        self.change(|d| {
            let mut p = d.places.get(place_id).cloned().unwrap_or_default();
            let before = p.clone();
            let preserved;
            let live_hunks = match keys {
                Some(keys) => keys,
                None => {
                    let live: HashSet<_> = live_paths.iter().map(|p| p.as_bytes()).collect();
                    preserved = p
                        .anchors
                        .iter()
                        .filter(|a| live.contains(a.key.path.as_slice()))
                        .map(|a| a.key.clone())
                        .collect::<Vec<_>>();
                    &preserved
                }
            };
            p.reconcile(live_paths, live_hunks)?;
            if p != before {
                d.places.insert(place_id.into(), p.clone());
                p.revision = p
                    .revision
                    .checked_add(1)
                    .ok_or_else(|| invalid("place revision exhausted"))?;
            }
            Ok(p)
        })
    }
    pub fn set_active_with_live(
        &self,
        place_id: &str,
        id: &str,
        paths: &[String],
        keys: &[HunkKey],
    ) -> WtResult<()> {
        self.set_active_checked(place_id, id, None, paths, keys)
    }
    pub fn set_active_checked(
        &self,
        place_id: &str,
        id: &str,
        expected: Option<u64>,
        paths: &[String],
        keys: &[HunkKey],
    ) -> WtResult<()> {
        self.change(|d| {
            let p = d.places.entry(place_id.into()).or_default();
            if expected.is_some_and(|r| r != p.revision) {
                return Err(invalid("stale changelist revision"));
            }
            list_mut(p, id)?;
            p.reconcile(paths, keys)?;
            p.active_id = id.into();
            Ok(())
        })
    }
    pub fn move_hunks(&self, place_id: &str, list_id: &str, hunks: &[HunkKey]) -> WtResult<()> {
        self.change(|d| {
            d.places
                .entry(place_id.into())
                .or_default()
                .move_hunks(list_id, hunks)
        })
    }
}
impl PlaceChangelists {
    pub(super) fn move_hunks(&mut self, list_id: &str, hunks: &[HunkKey]) -> WtResult<()> {
        let p = self;
        list_mut(p, list_id)?;
        let moved: HashSet<_> = hunks.iter().collect();
        let paths: HashSet<_> = hunks.iter().map(|k| k.path.as_slice()).collect();
        for l in &mut p.lists {
            l.hunks.retain(|k| !moved.contains(k));
            l.paths.retain(|path| {
                if !paths.contains(path.as_bytes()) {
                    return true;
                }
                l.hunks.extend(
                    p.anchors
                        .iter()
                        .filter(|a| a.key.path == path.as_bytes() && !moved.contains(&a.key))
                        .map(|a| a.key.clone()),
                );
                false
            });
        }
        let mut known: HashSet<_> = p.anchors.iter().map(|a| a.key.clone()).collect();
        for key in hunks {
            if known.insert(key.clone()) {
                p.anchors.push(anchor(key));
            }
        }
        let target = list_mut(p, list_id)?;
        let mut seen = HashSet::new();
        target
            .hunks
            .extend(hunks.iter().filter(|k| seen.insert(*k)).cloned());
        Ok(())
    }
}

#![deny(unsafe_code)]
//! Merge only the restored paths into the current place, never replace sibling lists.
use super::*;
use crate::git_client::{hunk_key::HunkKey, live::Live, *};
use std::collections::{BTreeSet, HashSet};

fn inspect(repo: &RepoContext, root: &Path, paths: &BTreeSet<String>) -> WtResult<Live> {
    let mut changes = ChangeTree::inspect(repo, root)?;
    changes.entries.retain(|e| paths.contains(&e.rel_path));
    Live::inspect(repo, root, &changes)
}
fn retain(view: &mut PlaceChangelists, keep: impl Fn(&HunkKey) -> bool) {
    for list in &mut view.lists {
        list.hunks.retain(&keep);
    }
    view.anchors.retain(|a| keep(&a.key));
    view.selection.included.retain(|s| keep(&s.anchor));
    view.selection.excluded.retain(|s| keep(&s.anchor));
}
fn add_file(view: &mut PlaceChangelists, path: &str, id: &str) {
    if let Some(list) = view.lists.iter_mut().find(|l| l.id == id) {
        list.paths.push(path.into());
    }
}
fn owner<'a>(view: &'a PlaceChangelists, path: &str, key: Option<&HunkKey>) -> Option<&'a str> {
    view.lists
        .iter()
        .find(|l| l.paths.iter().any(|p| p == path) || key.is_some_and(|k| l.hunks.contains(k)))
        .map(|l| l.id.as_str())
}

pub(super) fn snapshot(
    repo: &RepoContext,
    root: &Path,
    m: &mut ShelfManifest,
    selection: &SelectionSet,
) -> WtResult<()> {
    let paths = manifest_paths(m);
    let live = inspect(repo, root, &paths)?;
    let mut view = live.view;
    view.base_head = Some(m.base_oid.clone());
    let mut picks = HashSet::new();
    for (path, hs) in selection
        .hunk_selections()
        .iter()
        .filter(|(p, _)| m.partial_layers.contains_key(*p))
    {
        for h in hs {
            let key = live
                .work
                .get(path)
                .and_then(|keys| keys.get(h.hunk_index))
                .ok_or_else(|| invalid("missing live hunk"))?;
            picks.insert(key.clone());
        }
    }
    retain(&mut view, |k| {
        !m.partial_layers
            .contains_key(String::from_utf8_lossy(&k.path).as_ref())
            || picks.contains(k)
            || picks
                .iter()
                .any(|h| h.path == k.path && h.old_start0 == k.old_start0)
    });
    let old = live.store.checkout_place(&live.id, root, false)?;
    for path in paths {
        if m.partial_layers.contains_key(&path) {
            continue;
        }
        // Preserve a whole-file assignment as such. Anchors may still belong to it.
        if let Some(id) = owner(&old, &path, None) {
            for l in &mut view.lists {
                l.paths.retain(|p| p != &path);
                l.hunks.retain(|k| k.path != path.as_bytes());
            }
            add_file(&mut view, &path, id);
        } else if !view.lists.iter().any(|l| l.owned_paths().contains(&path)) {
            let active = view.active_id.clone();
            add_file(&mut view, &path, &active);
        }
    }
    m.changelists = Some(view.into());
    Ok(())
}

fn resolve(
    view: &mut PlaceChangelists,
    source: &PlaceChangelists,
    id: &str,
    target: Option<&str>,
) -> String {
    if let Some(t) = target {
        return t.into();
    }
    if view.lists.iter().any(|l| l.id == id) {
        return id.into();
    }
    let name = source
        .lists
        .iter()
        .find(|l| l.id == id)
        .map_or(id, |l| &l.name);
    let notice = format!(
        "Shelf source changelist {name} ({id}) no longer exists; assigned to active list {}",
        view.active_id
    );
    if !view.notices.contains(&notice) {
        view.notices.push(notice);
    }
    view.active_id.clone()
}

// Called after releasing the real index lock. Only the touched subset of the
// live projection is copied back; unrelated assignments and marks stay intact.
pub(super) fn refresh(
    repo: &RepoContext,
    root: &Path,
    m: &ShelfManifest,
    restore: bool,
    target: Option<&str>,
) -> WtResult<()> {
    let paths = manifest_paths(m);
    let live = inspect(repo, root, &paths)?;
    let store = live.store;
    let place = live.id;
    let mut view = store.checkout_place(&place, root, true)?;
    let target = if let Some(name) = target {
        match resolve_list_id(&view, name) {
            Some(id) => Some(id.to_owned()),
            None => {
                let list = store.create(&place, name)?;
                view = store.read_place(&place)?;
                Some(list.id)
            }
        }
    } else {
        None
    };
    let before = view.clone();
    let mut subset = live.view;
    for list in &view.lists {
        if !subset.lists.iter().any(|l| l.id == list.id) {
            subset.lists.push(list.clone());
        }
    }
    let fallback = PlaceChangelists::default();
    let source = m.changelists.as_ref().map_or(&fallback, |s| &s.place);
    if restore {
        for path in &paths {
            let whole = owner(source, path, None);
            let partial = m.partial_hunk_notes.contains_key(path);
            let keys: Vec<_> = live
                .keys
                .iter()
                .filter(|k| k.path == path.as_bytes())
                .collect();
            if keys.is_empty()
                || (!partial
                    && whole.is_some()
                    && !before
                        .lists
                        .iter()
                        .any(|l| l.hunks.iter().any(|k| k.path == path.as_bytes())))
            {
                for l in &mut subset.lists {
                    l.paths.retain(|p| p != path);
                    l.hunks.retain(|k| k.path != path.as_bytes());
                }
                let id = resolve(
                    &mut view,
                    source,
                    whole.unwrap_or(&source.active_id),
                    target.as_deref(),
                );
                add_file(&mut subset, path, &id);
                continue;
            }
            for key in keys {
                let saved = owner(source, path, Some(key)).or_else(|| {
                    let mut matches = source
                        .lists
                        .iter()
                        .flat_map(|l| l.hunks.iter().map(move |k| (k, &l.id)))
                        .filter(|(k, _)| {
                            k.path == key.path && k.removed == key.removed && k.added == key.added
                        });
                    let (_, id) = matches.next()?;
                    matches.next().is_none().then_some(id.as_str())
                });
                if saved.is_none() && m.partial_layers.contains_key(path) {
                    continue;
                }
                if saved.is_none() && owner(&before, path, Some(key)).is_some() {
                    continue;
                }
                let id = resolve(
                    &mut view,
                    source,
                    saved.unwrap_or(&source.active_id),
                    target.as_deref(),
                );
                for l in &mut subset.lists {
                    l.hunks.retain(|k| k != key);
                }
                subset
                    .lists
                    .iter_mut()
                    .find(|l| l.id == id)
                    .unwrap()
                    .hunks
                    .push(key.clone());
            }
        }
        for a in &source.anchors {
            if let Some(dest) = subset.anchors.iter_mut().find(|v| v.key == a.key) {
                *dest = a.clone();
            }
        }
        for (marks, saved) in [
            (&mut subset.selection.included, &source.selection.included),
            (&mut subset.selection.excluded, &source.selection.excluded),
        ] {
            for mark in saved {
                if live.keys.contains(&mark.anchor) && !marks.contains(mark) {
                    marks.push(mark.clone());
                }
            }
        }
    }
    retain(&mut view, |k| {
        !paths.contains(String::from_utf8_lossy(&k.path).as_ref())
    });
    for list in &mut view.lists {
        list.paths.retain(|p| !paths.contains(p));
        if let Some(from) = subset.lists.iter().find(|l| l.id == list.id) {
            list.paths.extend(from.paths.iter().cloned());
            list.hunks
                .extend(live.keys.iter().filter(|k| from.hunks.contains(k)).cloned());
        }
    }
    view.anchors.extend(subset.anchors);
    view.selection.included.extend(subset.selection.included);
    view.selection.excluded.extend(subset.selection.excluded);
    if before != view {
        if store.read_place(&place)? != before {
            return Err(invalid("changelist changed during shelf operation"));
        }
        store.restore_place_snapshot(&place, &view.into())?;
    }
    Ok(())
}

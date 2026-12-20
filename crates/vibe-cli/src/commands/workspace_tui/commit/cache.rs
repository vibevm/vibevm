#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum DiffPair {
    HeadIndex,
    IndexDisk,
    #[default]
    HeadDisk,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffKey {
    pub pair: DiffPair,
    pub mode: CommitMode,
    pub store_revision: u64,
    pub row: String,
    pub path: String,
    pub list: Option<String>,
    pub edits: Vec<anchors::Edit>,
    pub generation: u64,
}
impl CommitScreenState {
    pub(super) fn current_diff_key(&self) -> Option<DiffKey> {
        let s = self.snapshot.as_ref()?;
        let rows = self.rows();
        let row = rows.get(self.cursor)?;
        row.path.as_ref()?;
        Some(DiffKey {
            pair: row.pair,
            mode: s.mode,
            store_revision: s.lists.revision,
            row: row.key.clone(),
            path: row.path.clone()?,
            list: row.list.clone(),
            edits: s.files.get(row.path.as_ref()?).cloned().unwrap_or_default(),
            generation: self.generation,
        })
    }
}
use std::hash::{DefaultHasher, Hash, Hasher};
#[derive(Default)]
pub(super) struct CommitRenderCache {
    tree: Option<(u64, Arc<Vec<Row>>)>,
    #[cfg(test)]
    hits: usize,
}
impl CommitScreenState {
    fn tree_key_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        let Some(s) = &self.snapshot else {
            return h.finish();
        };
        (
            s.mode as u8,
            s.lists.revision,
            self.generation,
            &self.filter,
            self.grouping as u8,
            &self.collapsed,
            self.amend,
            self.amend_preview.as_ref().map(|p| &p.changed_paths),
        )
            .hash(&mut h);
        let changes = &s.repo.changes;
        changes.entries.len().hash(&mut h);
        for e in &changes.entries {
            (
                &e.rel_path,
                &e.old_path,
                std::mem::discriminant(&e.kind),
                e.is_dir,
                e.staged_outside_vwt,
                e.staged,
                e.unstaged,
            )
                .hash(&mut h);
        }
        let conflicts = &s.repo.conflicts;
        (conflicts.in_progress.is_some(), conflicts.entries.len()).hash(&mut h);
        for e in &conflicts.entries {
            e.rel_path.hash(&mut h);
        }
        (&s.lists.active_id, s.lists.lists.len()).hash(&mut h);
        for l in &s.lists.lists {
            (&l.id, &l.name, &l.paths, &l.hunks).hash(&mut h);
        }
        s.shelves.len().hash(&mut h);
        for shelf in &s.shelves {
            (&shelf.shelf_id, &shelf.title, &shelf.branch).hash(&mut h);
            for entries in [
                &shelf.staged_entries,
                &shelf.working_entries,
                &shelf.untracked_entries,
            ] {
                entries.len().hash(&mut h);
                for e in entries {
                    e.path.hash(&mut h);
                }
            }
        }
        s.stashes.len().hash(&mut h);
        for stash in &s.stashes {
            (stash.index, &stash.selector, &stash.message).hash(&mut h);
        }
        h.finish()
    }
    pub(super) fn rows(&self) -> Arc<Vec<Row>> {
        let key = self.tree_key_hash();
        {
            let cache = &mut *self.render_cache.borrow_mut();
            if let Some((old, rows)) = &cache.tree
                && *old == key
            {
                #[cfg(test)]
                {
                    cache.hits += 1;
                }
                return rows.clone();
            }
        }
        let rows = Arc::new(self.build_rows());
        self.render_cache.borrow_mut().tree = Some((key, rows.clone()));
        rows
    }
    #[cfg(test)]
    pub(crate) fn cache_hits_for_test(&self) -> usize {
        self.render_cache.borrow().hits
    }
    #[cfg(test)]
    pub(crate) fn seed_for_cache_test(&mut self) {
        let repo = tests::fixture();
        let root = repo.path();
        let mut selection = SelectionSet::default();
        let known_paths = vec!["src/auth.rs".to_owned()];
        selection.select_all(&known_paths);
        execute(
            root,
            Command::RunShelveSelected {
                selection,
                known_paths,
                title: Some("saved".into()),
                keep_local: true,
            },
        )
        .unwrap();
        self.load_sync_for_test(root);
        assert!(!self.snapshot.as_ref().unwrap().shelves.is_empty());
        self.collapsed.clear();
        let path = "a.txt".to_owned();
        let Reply::DiffAndHunks {
            diff, raw_hunks, ..
        } = execute(
            root,
            Command::LoadDiffAndHunks {
                key: None,
                prefs: Default::default(),
                show: false,
                rel_path: path.clone(),
                old_path: None,
                reveal_secrets: false,
            },
        )
        .unwrap()
        else {
            panic!()
        };
        self.diff = Some(diff);
        self.diff_path = Some(path.clone());
        self.raw_hunks.insert(path, raw_hunks);
        assert!(self.selectable_hunks().is_some());
    }
}

#[test]
fn rows_hit_and_same_length_shelf_rename_misses() {
    let mut s = CommitScreenState::default();
    s.seed_for_cache_test();
    let rows = s.rows();
    let before = s.cache_hits_for_test();
    assert!(Arc::ptr_eq(&rows, &s.rows()));
    assert_eq!(s.cache_hits_for_test(), before + 1);
    s.snapshot.as_mut().unwrap().shelves[0].title = Some("other".into());
    assert!(s.rows().iter().any(|r| r.label == "other"));
    assert_eq!(s.cache_hits_for_test(), before + 1);
}

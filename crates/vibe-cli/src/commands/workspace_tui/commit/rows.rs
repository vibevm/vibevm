#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
impl CommitScreenState {
    pub(super) fn list_slot(&self, id: &str) -> Option<u8> {
        let s = self.snapshot.as_ref()?;
        let (n, l) = s.lists.lists.iter().enumerate().find(|(_, l)| l.id == id)?;
        Some(l.color_slot.unwrap_or((n % 6 + 1) as u8).clamp(1, 6))
    }
    pub(super) fn inactive_edit(&self, id: &str) -> bool {
        self.snapshot.as_ref().is_some_and(|s| {
            id != s.lists.active_id
                && s.files
                    .values()
                    .flatten()
                    .any(|e| e.owner == id && e.edited_while_inactive)
        })
    }
    pub(super) fn build_rows(&self) -> Vec<Row> {
        let Some(s) = &self.snapshot else {
            return vec![];
        };
        let mut rows = vec![];
        let conflicts = &s.repo.conflicts;
        if conflicts.in_progress.is_some() || !conflicts.entries.is_empty() {
            let paths = conflicts
                .entries
                .iter()
                .map(|e| e.rel_path.clone())
                .collect();
            self.group_rows(&mut rows, "conflicts", "", None, paths, 1);
        }
        if let Some(p) = self.amend_preview.as_ref().filter(|_| self.amend) {
            if !p.changed_paths.is_empty() {
                self.group_rows(
                    &mut rows,
                    "last-commit",
                    "",
                    None,
                    p.changed_paths.clone(),
                    7,
                );
            }
        }
        if self.staging() {
            let mut groups = [("unstaged", 3), ("staged", 2)];
            if self.staged_first {
                groups.reverse();
            }
            for (key, category) in groups {
                let paths = s.stage_paths(category == 2, false);
                if !paths.is_empty() {
                    self.group_rows(&mut rows, key, "", None, paths, category);
                }
            }
        } else {
            for list in &s.lists.lists {
                self.group_rows(
                    &mut rows,
                    &format!("list:{}", list.id),
                    &list.name,
                    Some(&list.id),
                    list.paths.clone(),
                    if list.id == DEFAULT_CHANGELIST_ID {
                        2
                    } else {
                        3
                    },
                );
            }
        }
        let conflicts = conflict_paths(&s.repo);
        let paths = s
            .repo
            .changes
            .entries
            .iter()
            .filter(|e| {
                e.kind == ChangeKind::Untracked
                    && (self.staging()
                        || !s.lists.lists.iter().any(|l| l.paths.contains(&e.rel_path)))
                    && !e.is_dir
                    && !conflicts.contains(e.rel_path.as_str())
            })
            .map(|e| e.rel_path.clone())
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            self.group_rows(&mut rows, "untracked", "", None, paths, 4);
        }
        if !rows.is_empty() || !s.shelves.is_empty() || !s.stashes.is_empty() {
            self.shelf_rows(&mut rows);
        }
        rows
    }
    fn group_rows(
        &self,
        rows: &mut Vec<Row>,
        key: &str,
        label: &str,
        list: Option<&str>,
        mut paths: Vec<String>,
        category: u8,
    ) {
        let pair = match (self.staging(), category) {
            (true, 2) => DiffPair::HeadIndex,
            (true, 3 | 4) => DiffPair::IndexDisk,
            _ => DiffPair::HeadDisk,
        };
        let filter = self.filter.to_lowercase();
        paths.retain(|p| p.to_lowercase().contains(&filter));
        if paths.is_empty()
            && (category == 4
                || matches!(category, 2 | 3) && (self.staging() || !filter.is_empty()))
        {
            return;
        }
        paths.sort_by(|a, b| a.split('/').cmp(b.split('/')));
        rows.push(Row {
            pair,
            key: key.into(),
            label: label.into(),
            depth: 0,
            path: None,
            list: list.map(str::to_owned),
            paths: paths.clone(),
            category,
        });
        if self.collapsed.contains(key) {
            return;
        }
        let mut folders = BTreeMap::<String, Vec<String>>::new();
        if self.grouping != CommitGrouping::Flat {
            for path in &paths {
                for (i, _) in path.match_indices('/') {
                    folders
                        .entry(path[..i].to_owned())
                        .or_default()
                        .push(path.clone());
                    if self.grouping == CommitGrouping::Module {
                        break;
                    }
                }
            }
        }
        for path in &paths {
            let parts: Vec<_> = path.split('/').collect();
            let depth = match self.grouping {
                CommitGrouping::Flat => 0,
                CommitGrouping::Module => usize::from(parts.len() > 1),
                CommitGrouping::Directory => parts.len() - 1,
            };
            let mut hidden = false;
            for n in 1..=depth {
                let folder = parts[..n].join("/");
                let folder_key = format!("{key}/{folder}");
                if let Some(paths) = folders.remove(&folder) {
                    rows.push(Row {
                        pair,
                        key: folder_key.clone(),
                        label: parts[n - 1].into(),
                        depth: n,
                        path: None,
                        list: list.map(str::to_owned),
                        paths,
                        category: match category {
                            1 => 11,
                            7 => 7,
                            _ => 0,
                        },
                    });
                }
                if self.collapsed.contains(&folder_key) {
                    hidden = true;
                    break;
                }
            }
            if !hidden {
                let label = if self.grouping == CommitGrouping::Directory {
                    parts.last().copied().unwrap_or_default().to_owned()
                } else if depth > 0 {
                    parts[depth..].join("/")
                } else {
                    path.clone()
                };
                rows.push(Row {
                    pair,
                    key: format!("{pair:?}:{key}/{path}"),
                    label,
                    depth: depth + 1,
                    path: Some(path.clone()),
                    list: list.map(str::to_owned),
                    paths: vec![path.clone()],
                    category: if category == 1 {
                        8
                    } else if category == 7 {
                        7
                    } else {
                        0
                    },
                });
            }
        }
    }
}

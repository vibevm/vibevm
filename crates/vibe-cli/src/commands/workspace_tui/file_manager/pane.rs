#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::super::dir_prober::FileEntryMeta;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
#[derive(Default, Copy, Clone, PartialEq, Debug)]
pub(super) enum SortKey {
    #[default]
    Name,
    Ext,
    Size,
    MTime,
    Unsorted,
}
#[derive(Default, Copy, Clone, PartialEq)]
pub(super) enum PaneViewMode {
    #[default]
    Full,
    Brief,
    Long,
}
#[derive(Default)]
pub(super) struct Pane {
    pub view: PaneViewMode,
    pub sort: SortKey,
    pub sort_rev: bool,
    pub page: usize,
    pub meta: std::collections::HashMap<PathBuf, FileEntryMeta>,
    pub history: Vec<PathBuf>,
    pub at: usize,
    pub(super) pending_focus: Option<PathBuf>,
    parent: Option<(PathBuf, bool)>,
    order: Vec<(PathBuf, bool)>,
    pub root: PathBuf,
    pub rows: Vec<(PathBuf, bool)>,
    pub cursor: usize,
    pub marks: BTreeSet<PathBuf>,
    pub filter: String,
    pub hidden: bool,
    pub hide_ignored: bool,
    pub follow_dirs: bool,
    pub generation: u64,
    pub listing_rev: u64,
    pub pending: bool,
    pub panelized: bool,
    pub truncated: bool,
}
pub(super) fn next_listing_rev() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
impl Pane {
    pub fn new(path: PathBuf) -> Self {
        Self {
            history: vec![path.clone()],
            root: path,
            pending: true,
            ..Self::default()
        }
    }
    pub fn visible(&self) -> impl Iterator<Item = &(PathBuf, bool)> {
        self.parent
            .iter()
            .filter(|_| self.filter.is_empty())
            .chain(self.rows.iter().filter(|(p, _)| {
                p.file_name().is_some_and(|n| {
                    let s = n.to_string_lossy();
                    (self.hidden || !s.starts_with('.')) && s.contains(&self.filter)
                })
            }))
    }
    pub fn selected(&self) -> Option<&(PathBuf, bool)> {
        self.visible().nth(self.cursor)
    }
    pub fn target(&self) -> &Path {
        self.selected()
            .filter(|(_, dir)| *dir)
            .map_or(self.root.as_path(), |(p, _)| p.as_path())
    }
    pub fn sources(&self) -> Vec<PathBuf> {
        if self.marks.is_empty() {
            self.selected()
                .filter(|_| !self.up())
                .map(|(p, _)| p.clone())
                .into_iter()
                .collect()
        } else {
            self.marks.iter().cloned().collect()
        }
    }
    pub fn up(&self) -> bool {
        self.cursor == 0 && self.parent.is_some() && self.filter.is_empty()
    }
    pub fn enter(&mut self, path: PathBuf) {
        self.panelized = false;
        if self.history[self.at] != path {
            self.history.truncate(self.at + 1);
            self.history.push(path.clone());
            self.at += 1;
        }
        self.pending_focus = (self.root.parent() == Some(&path)).then(|| self.root.clone());
        self.root = path;
        self.listing_rev = 0;
        self.generation = self.generation.wrapping_add(1);
        self.pending = true;
        self.parent = None;
        self.cursor = 0;
        self.filter.clear();
        self.rows.clear();
        self.order.clear();
        self.marks.clear();
        self.meta.clear();
    }
    pub fn update(&mut self, rows: Vec<(PathBuf, bool)>, truncated: bool) {
        self.order = rows;
        self.truncated = truncated;
        self.meta.clear();
        self.marks
            .retain(|p| self.order.iter().any(|(q, _)| p == q));
        self.sort_rows();
    }
    pub fn set_panelized(&mut self, paths: Vec<PathBuf>) {
        self.panelized = true;
        self.listing_rev = 0;
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
        self.truncated = false;
        self.marks.clear();
        self.filter.clear();
        self.pending_focus = None;
        self.meta.clear();
        self.rows.clear();
        self.parent = None;
        self.order = paths.into_iter().map(|p| (p, false)).collect();
        self.sort_rows();
    }
    pub fn sort_rows(&mut self) {
        use SortKey::*;
        let before = self
            .pending_focus
            .take()
            .or_else(|| self.selected().map(|r| r.0.clone()));
        self.parent = if self.panelized {
            Some((self.root.clone(), true))
        } else {
            self.root.parent().map(|p| (p.into(), true))
        };
        self.rows.clone_from(&self.order);
        if self.sort != Unsorted {
            let value = |p: &PathBuf| {
                self.meta.get(p).map(|m| {
                    if self.sort == Size {
                        m.size
                    } else {
                        m.mtime_secs
                    }
                })
            };
            self.rows.sort_by(|(p, d), (q, e)| {
                e.cmp(d)
                    .then(match self.sort {
                        Ext => p.extension().cmp(&q.extension()),
                        Size | MTime => value(q).cmp(&value(p)),
                        _ => p.cmp(q),
                    })
                    .then(p.cmp(q))
            });
        }
        if self.sort_rev {
            self.rows.reverse()
        }
        let pos = self.visible().position(|(p, _)| Some(p) == before.as_ref());
        self.cursor = pos.unwrap_or_else(|| {
            usize::from(
                self.parent.is_some() && self.filter.is_empty() && self.visible().nth(1).is_some(),
            )
        });
    }
    pub fn mask(&mut self, kind: u8, text: &str) {
        for (path, _) in self.visible().filter(|r| !r.1).cloned().collect::<Vec<_>>() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut ok = vec![false; name.chars().count() + 1];
            ok[0] = true;
            for c in text.chars() {
                let mut prev = ok[0];
                ok[0] &= c == '*';
                for (i, n) in name.chars().enumerate() {
                    let next = if c == '*' {
                        ok[i] || ok[i + 1]
                    } else {
                        prev && (c == '?' || c == n)
                    };
                    prev = std::mem::replace(&mut ok[i + 1], next);
                }
            }
            if ok.last() == Some(&true)
                && (kind == b'+' || !self.marks.remove(&path) && kind == b'*')
            {
                self.marks.insert(path);
            }
        }
    }
}

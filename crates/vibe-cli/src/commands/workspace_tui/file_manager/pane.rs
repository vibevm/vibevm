specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
#[derive(Default)]
pub(super) struct Pane {
    pub root: PathBuf,
    pub rows: Vec<(PathBuf, bool)>,
    pub cursor: usize,
    pub marks: BTreeSet<PathBuf>,
    pub filter: String,
    pub hidden: bool,
    pub generation: u64,
    pub pending: bool,
    pub truncated: bool,
}
impl Pane {
    pub fn new(path: PathBuf) -> Self {
        Self {
            root: path,
            pending: true,
            ..Self::default()
        }
    }
    pub fn visible(&self) -> impl Iterator<Item = &(PathBuf, bool)> {
        self.rows.iter().filter(|(p, _)| {
            p.file_name().is_some_and(|n| {
                let s = n.to_string_lossy();
                (self.hidden || !s.starts_with('.')) && s.contains(&self.filter)
            })
        })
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
                .map(|(p, _)| p.clone())
                .into_iter()
                .collect()
        } else {
            self.marks.iter().cloned().collect()
        }
    }
    pub fn enter(&mut self, path: PathBuf) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            ..Self::new(path)
        }
    }
    pub fn update(&mut self, mut rows: Vec<(PathBuf, bool)>, truncated: bool) {
        let before = self.selected().map(|(p, _)| p.clone());
        rows.sort_by(|(p, d), (q, e)| e.cmp(d).then(p.cmp(q)));
        self.rows = rows;
        self.truncated = truncated;
        self.marks.retain(|p| self.rows.iter().any(|(q, _)| p == q));
        let cursor = self
            .visible()
            .position(|(p, _)| Some(p) == before.as_ref())
            .unwrap_or_else(|| self.cursor.min(self.visible().count().saturating_sub(1)));
        self.cursor = cursor;
    }
}

#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::relative;
use std::collections::{BTreeMap, BTreeSet};
/// Subtree checkbox state.
/// ```
/// let _ = vibe_wt::git_client::CheckState::Partial;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    /// No selected leaves.
    Unchecked,
    /// Some selected leaves.
    Partial,
    /// All selected leaves.
    Checked,
}
/// Reserved inclusive line interval.
/// ```
/// let _ = vibe_wt::git_client::LineRange { start: 1, end: 2 };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRange {
    /// First line.
    pub start: usize,
    /// Last line.
    pub end: usize,
}
/// Reserved hunk selection; commits currently operate on whole leaves.
/// ```
/// let _ = vibe_wt::git_client::HunkSelection { hunk_index: 0, lines: None };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkSelection {
    /// Zero-based hunk number.
    pub hunk_index: usize,
    /// Selected lines, or the whole hunk.
    pub lines: Option<Vec<LineRange>>,
}
/// Explicit inclusion and exclusion rules; initially nothing is selected.
/// ```
/// assert!(!vibe_wt::git_client::SelectionSet::default().is_selected("a"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct SelectionSet {
    included: BTreeSet<String>,
    excluded: BTreeSet<String>,
    hunk_selections: BTreeMap<String, Vec<HunkSelection>>,
}
fn within(path: &str, parent: &str) -> bool {
    path == parent
        || path
            .strip_prefix(parent)
            .is_some_and(|s| s.starts_with('/'))
}
fn normalized(path: &str) -> Option<&str> {
    relative(path.trim_matches('/')).ok()
}
impl SelectionSet {
    /// Toggle a leaf or an entire subtree; malformed paths are ignored.
    /// ```
    /// let mut s = vibe_wt::git_client::SelectionSet::default();
    /// s.toggle_path("dir", true, &["dir/a".into()]);
    /// assert!(s.is_selected("dir/a"));
    /// ```
    pub fn toggle_path(&mut self, path: &str, is_dir: bool, all_leaf_paths: &[String]) {
        let Some(path) = normalized(path) else {
            return;
        };
        let checked =
            self.state_for_with_leaves(path, is_dir, all_leaf_paths) == CheckState::Checked;
        self.hunk_selections.retain(|p, _| !within(p, path));
        self.included.retain(|p| !within(p, path));
        self.excluded.retain(|p| !within(p, path));
        if checked {
            self.excluded.insert(path.into());
        } else {
            self.included.insert(path.into());
        }
        // Collapse a fully unchecked known subtree, so the rule-only checkbox
        // agrees with the exact finite inventory after its last leaf is toggled.
        let empty: Vec<_> = self
            .included
            .iter()
            .filter(|p| {
                let leaves: Vec<_> = all_leaf_paths
                    .iter()
                    .filter(|leaf| within(leaf, p))
                    .collect();
                !leaves.is_empty() && leaves.iter().all(|leaf| !self.is_selected(leaf))
            })
            .cloned()
            .collect();
        for parent in empty {
            self.included.retain(|p| !within(p, &parent));
            self.excluded.retain(|p| !within(p, &parent));
            self.excluded.insert(parent);
        }
    }
    /// Select exactly the supplied paths.
    /// ```
    /// let mut s = vibe_wt::git_client::SelectionSet::default();
    /// s.select_all(&["a".into()]); assert!(s.is_selected("a"));
    /// ```
    pub fn select_all(&mut self, paths: &[String]) {
        self.clear_all();
        self.included.extend(
            paths
                .iter()
                .filter_map(|s| normalized(s).map(str::to_owned)),
        );
    }
    /// Clear path and reserved hunk selection.
    /// ```
    /// vibe_wt::git_client::SelectionSet::default().clear_all();
    /// ```
    pub fn clear_all(&mut self) {
        self.included.clear();
        self.excluded.clear();
        self.hunk_selections.clear();
    }
    /// Evaluate the most specific rule for a leaf.
    /// ```
    /// assert!(!vibe_wt::git_client::SelectionSet::default().is_selected("a"));
    /// ```
    pub fn is_selected(&self, leaf_path: &str) -> bool {
        let Some(path) = normalized(leaf_path) else {
            return false;
        };
        let inc = self
            .included
            .iter()
            .filter(|p| within(path, p))
            .map(String::len)
            .max();
        let exc = self
            .excluded
            .iter()
            .filter(|p| within(path, p))
            .map(String::len)
            .max();
        inc.is_some() && inc > exc
    }
    /// Infer state from rules; use the leaf-aware API for an exact finite tree.
    /// ```
    /// use vibe_wt::git_client::{SelectionSet, CheckState};
    /// assert_eq!(SelectionSet::default().state_for("dir", true), CheckState::Unchecked);
    /// ```
    pub fn state_for(&self, path: &str, is_dir: bool) -> CheckState {
        let Some(path) = normalized(path) else {
            return CheckState::Unchecked;
        };
        if self
            .hunk_selections
            .iter()
            .any(|(p, h)| !h.is_empty() && (p == path || is_dir && within(p, path)))
        {
            return CheckState::Partial;
        }
        let selected = self.is_selected(path);
        if is_dir
            && (self
                .included
                .iter()
                .any(|p| p != path && within(p, path) && self.is_selected(p))
                && !selected
                || self
                    .excluded
                    .iter()
                    .any(|p| p != path && within(p, path) && !self.is_selected(p))
                    && selected)
        {
            CheckState::Partial
        } else if selected {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        }
    }
    /// Evaluate the exact state over known descendants.
    /// ```
    /// let _ = vibe_wt::git_client::SelectionSet::state_for_with_leaves;
    /// ```
    pub fn state_for_with_leaves(
        &self,
        path: &str,
        is_dir: bool,
        all_leaf_paths: &[String],
    ) -> CheckState {
        let Some(path) = normalized(path) else {
            return CheckState::Unchecked;
        };
        if !is_dir {
            return self.state_for(path, false);
        }
        let leaves: Vec<_> = all_leaf_paths.iter().filter(|p| within(p, path)).collect();
        if leaves.is_empty() {
            return self.state_for(path, true);
        }
        if leaves.iter().any(|p| {
            self.hunk_selections
                .get(p.as_str())
                .is_some_and(|h| !h.is_empty())
        }) {
            return CheckState::Partial;
        }
        let count = leaves.iter().filter(|p| self.is_selected(p)).count();
        if count == 0 {
            CheckState::Unchecked
        } else if count == leaves.len() {
            CheckState::Checked
        } else {
            CheckState::Partial
        }
    }
    /// Resolve only exact candidate leaves, never directory selection rules.
    /// ```
    /// let s = vibe_wt::git_client::SelectionSet::default();
    /// assert!(s.resolve_selected_paths(&["a".into()]).is_empty());
    /// ```
    pub fn resolve_selected_paths<'a>(&self, candidates: &'a [String]) -> Vec<&'a str> {
        candidates
            .iter()
            .filter(|p| {
                relative(p).is_ok()
                    && (self.is_selected(p)
                        || self
                            .hunk_selections
                            .get(p.as_str())
                            .is_some_and(|h| !h.is_empty()))
            })
            .filter(|p| !candidates.iter().any(|q| q != *p && within(q, p)))
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    /// Count only changed raw lines, honoring hunk precedence over file rules.
    /// ```
    /// let _ = vibe_wt::git_client::SelectionSet::state_for_raw_hunks;
    /// ```
    pub fn state_for_raw_hunks(&self, rel_path: &str, hunks: &[super::RawHunk]) -> CheckState {
        let Some(selections) = self.hunk_selections.get(rel_path).filter(|h| !h.is_empty()) else {
            return self.state_for(rel_path, false);
        };
        let (mut total, mut selected) = (0, 0);
        for h in hunks {
            for (i, l) in h
                .lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.kind != super::RawLineKind::Context)
            {
                let _ = l;
                total += 1;
                selected += usize::from(selections.iter().any(|s| {
                    s.hunk_index == h.hunk_index
                        && s.lines
                            .as_ref()
                            .is_none_or(|rs| rs.iter().any(|r| r.start <= i && i <= r.end))
                }));
            }
        }
        if selected == 0 {
            CheckState::Unchecked
        } else if selected == total {
            CheckState::Checked
        } else {
            CheckState::Partial
        }
    }
    /// Store a reserved hunk selection, replacing the same hunk index.
    /// ```
    /// let mut s = vibe_wt::git_client::SelectionSet::default();
    /// s.select_hunk("a", vibe_wt::git_client::HunkSelection { hunk_index: 0, lines: None });
    /// ```
    pub fn select_hunk(&mut self, path: &str, selection: HunkSelection) {
        if let Some(path) = normalized(path) {
            let hunks = self.hunk_selections.entry(path.into()).or_default();
            hunks.retain(|h| h.hunk_index != selection.hunk_index);
            hunks.push(selection);
            hunks.sort_by_key(|h| h.hunk_index);
        }
    }
    /// Clear reserved selections for one path.
    /// ```
    /// vibe_wt::git_client::SelectionSet::default().clear_hunks("a");
    /// ```
    pub fn clear_hunks(&mut self, path: &str) {
        if let Some(path) = normalized(path) {
            self.hunk_selections.remove(path);
        }
    }
    /// Reserved selections indexed by normalized relative path.
    /// ```
    /// assert!(vibe_wt::git_client::SelectionSet::default().hunk_selections().is_empty());
    /// ```
    pub fn hunk_selections(&self) -> &BTreeMap<String, Vec<HunkSelection>> {
        &self.hunk_selections
    }
}

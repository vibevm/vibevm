//! Stable identities survive provider navigation and view changes.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkShelf {
    ids: BTreeSet<String>,
}

impl MarkShelf {
    pub fn ids(&self) -> &BTreeSet<String> {
        &self.ids
    }
    pub fn toggle(&mut self, id: impl Into<String>) {
        let id = id.into();
        if !self.ids.remove(&id) {
            self.ids.insert(id);
        }
    }
    pub fn extend_range(&mut self, ids: impl IntoIterator<Item = String>) {
        self.ids.extend(ids);
    }
    pub fn clear(&mut self) {
        self.ids.clear();
    }
    /// Candidates pair stable identities with display names; patterns match names.
    pub fn mark_glob<'a>(
        &mut self,
        candidates: impl IntoIterator<Item = (&'a str, &'a str)>,
        pattern: &str,
    ) {
        for (id, name) in candidates {
            if glob_matches(pattern, name) {
                self.ids.insert(id.into());
            }
        }
    }
    pub fn unmark_glob<'a>(
        &mut self,
        candidates: impl IntoIterator<Item = (&'a str, &'a str)>,
        pattern: &str,
    ) {
        for (id, name) in candidates {
            if glob_matches(pattern, name) {
                self.ids.remove(id);
            }
        }
    }
    pub fn invert<'a>(&mut self, candidates: impl IntoIterator<Item = &'a str>) {
        // A provider can expose one identity more than once in a flattened tree.
        for id in candidates.into_iter().collect::<BTreeSet<_>>() {
            self.toggle(id);
        }
    }
}

/// Unicode-aware shell-style '*' (zero or more chars) and '?' (one char).
/// Other characters are literal. Dynamic programming avoids recursive explosion.
fn glob_matches(pattern: &str, name: &str) -> bool {
    let text: Vec<_> = name.chars().collect();
    let mut row = vec![false; text.len() + 1];
    row[0] = true;
    for token in pattern.chars() {
        let mut next = vec![false; row.len()];
        next[0] = token == '*' && row[0];
        for (i, ch) in text.iter().enumerate() {
            next[i + 1] = if token == '*' {
                row[i + 1] || next[i]
            } else {
                row[i] && (token == '?' || token == *ch)
            };
        }
        row = next;
    }
    row[text.len()]
}

/// Parent graphs are expected to be acyclic. A malformed cycle is bounded by
/// `seen`; within a marked cycle retain its lexically first identity so a bad
/// provider cannot silently erase the entire user's selection.
pub fn deduplicate_subtrees(
    marked: &BTreeSet<String>,
    parent_of: impl Fn(&str) -> Option<String>,
) -> BTreeSet<String> {
    marked
        .iter()
        .filter(|id| {
            let mut seen = BTreeSet::from([(*id).clone()]);
            let mut ancestors = BTreeSet::new();
            let mut next = parent_of(id);
            let mut cycle_to_self = false;
            while let Some(parent) = next {
                if !seen.insert(parent.clone()) {
                    cycle_to_self = parent == **id;
                    break;
                }
                ancestors.insert(parent.clone());
                next = parent_of(&parent);
            }
            !ancestors
                .iter()
                .any(|parent| marked.contains(parent) && (!cycle_to_self || parent < *id))
        })
        .cloned()
        .collect()
}

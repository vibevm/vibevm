#![deny(unsafe_code)]

use std::collections::VecDeque;

use super::selection::SelectionSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UndoEntry {
    pub(crate) applied_version: u64,
    pub(crate) char_start: usize,
    pub(crate) deleted: String,
    pub(crate) inserted: String,
    pub(crate) before: SelectionSet,
    pub(crate) after: SelectionSet,
    pub(crate) label: String,
}

/// Entries before the cursor are applied; the rest are available for redo.
#[derive(Clone, Debug)]
pub(crate) struct UndoStack {
    entries: VecDeque<UndoEntry>,
    max_entries: usize,
    cursor: usize,
    saved: Option<usize>,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(1_000)
    }
}

impl UndoStack {
    pub(crate) fn new(max_entries: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            max_entries,
            cursor: 0,
            saved: Some(0),
        }
    }

    pub(crate) fn push(&mut self, entry: UndoEntry) {
        self.entries.truncate(self.cursor);
        // A saved revision on the discarded redo branch is no longer reachable.
        self.saved = self.saved.filter(|&pos| pos <= self.cursor);
        self.entries.push_back(entry);
        self.cursor += 1;
        if self.cursor > self.max_entries {
            self.entries.pop_front();
            self.cursor -= 1;
            self.saved = self.saved.and_then(|pos| pos.checked_sub(1));
        }
    }

    pub(crate) fn pop_undo(&mut self) -> Option<UndoEntry> {
        self.cursor = self.cursor.checked_sub(1)?;
        Some(self.entries[self.cursor].clone())
    }

    pub(crate) fn pop_redo(&mut self, version: u64) -> Option<UndoEntry> {
        let entry = self.entries.get_mut(self.cursor)?;
        entry.applied_version = version;
        self.cursor += 1;
        Some(entry.clone())
    }

    pub(crate) fn undo_len(&self) -> usize {
        self.cursor
    }
    pub(crate) fn redo_len(&self) -> usize {
        self.entries.len().saturating_sub(self.cursor)
    }
    pub(crate) fn can_undo(&self) -> bool {
        self.cursor > 0
    }
    pub(crate) fn can_redo(&self) -> bool {
        self.cursor < self.entries.len()
    }
    pub(crate) fn mark_saved(&mut self) {
        self.saved = Some(self.cursor);
    }
    pub(crate) fn is_at_saved(&self) -> bool {
        self.saved == Some(self.cursor)
    }
    pub(crate) fn clear(&mut self) {
        *self = Self::new(self.max_entries);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> UndoEntry {
        UndoEntry {
            applied_version: 1,
            char_start: 0,
            deleted: String::new(),
            inserted: "a".into(),
            before: SelectionSet::point(0),
            after: SelectionSet::point(1),
            label: "insert".into(),
        }
    }

    #[test]
    fn saved_boundary_tracks_eviction_and_branching() {
        let mut stack = UndoStack::new(2);
        stack.push(entry());
        stack.mark_saved();
        stack.push(entry());
        stack.push(entry());
        stack.pop_undo();
        stack.pop_undo();
        assert!(!stack.can_undo());
        assert!(stack.is_at_saved());
        stack.pop_redo(6);
        stack.mark_saved();
        stack.pop_undo();
        stack.push(entry());
        assert!(!stack.can_redo());
        assert!(!stack.is_at_saved());
    }

    #[test]
    fn zero_depth_still_tracks_unsaved_changes() {
        let mut stack = UndoStack::new(0);
        stack.push(entry());
        assert!(!stack.can_undo());
        assert!(!stack.is_at_saved());
    }
}

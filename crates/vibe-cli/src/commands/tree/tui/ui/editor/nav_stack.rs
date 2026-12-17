//! Bounded jump history, excluding the current location.
#![deny(unsafe_code)]

use super::EditorPosition;
use std::{collections::VecDeque, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NavLocation {
    pub(crate) path: PathBuf,
    pub(crate) position: EditorPosition,
}

#[derive(Clone, Debug)]
pub(crate) struct NavigationStack {
    capacity: usize,
    back: VecDeque<NavLocation>,
    forward: Vec<NavLocation>,
}

impl Default for NavigationStack {
    fn default() -> Self {
        Self::new(64)
    }
}

impl NavigationStack {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            back: VecDeque::new(),
            forward: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, loc: NavLocation) {
        self.forward.clear();
        if self.back.back() == Some(&loc) {
            return;
        }
        if self.back.len() == self.capacity {
            self.back.pop_front();
        }
        self.back.push_back(loc);
    }

    pub(crate) fn remove_path(&mut self, path: &std::path::Path) {
        self.back.retain(|loc| loc.path != path);
        self.forward.retain(|loc| loc.path != path);
    }
    pub(crate) fn pop_back_raw(&mut self) -> Option<NavLocation> {
        self.back.pop_back()
    }
    pub(crate) fn pop_forward_raw(&mut self) -> Option<NavLocation> {
        self.forward.pop()
    }
    pub(crate) fn push_back_raw(&mut self, loc: NavLocation) {
        self.back.push_back(loc);
    }
    pub(crate) fn push_forward_raw(&mut self, loc: NavLocation) {
        self.forward.push(loc);
    }

    pub(crate) fn back(&mut self, current: NavLocation) -> Option<NavLocation> {
        let target = self.pop_back_raw()?;
        self.push_forward_raw(current);
        Some(target)
    }

    pub(crate) fn forward(&mut self, current: NavLocation) -> Option<NavLocation> {
        let target = self.pop_forward_raw()?;
        self.push_back_raw(current);
        Some(target)
    }

    pub(crate) fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub(crate) fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    pub(crate) fn len(&self) -> usize {
        self.back.len() + self.forward.len()
    }
    pub(crate) fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
    }
}

impl NavLocation {
    fn same_line(&self, other: &Self) -> bool {
        self.path == other.path && self.position.line == other.position.line
    }
}

#[derive(Clone, Debug)]
pub(crate) struct EditLocationStack {
    entries: VecDeque<NavLocation>,
    capacity: usize,
    // Exclusive upper bound of the entries still to visit.
    cursor: usize,
}

impl Default for EditLocationStack {
    fn default() -> Self {
        Self::new(64)
    }
}

impl EditLocationStack {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            capacity,
            cursor: 0,
        }
    }

    pub(crate) fn record(&mut self, loc: NavLocation) {
        if self.capacity == 0 {
            return;
        }
        if let Some(last) = self.entries.back_mut()
            && last.same_line(&loc)
        {
            *last = loc;
        } else {
            if self.entries.len() == self.capacity {
                self.entries.pop_front();
            }
            self.entries.push_back(loc);
        }
        self.reset_cursor();
    }

    pub(crate) fn step_back(&mut self, current: &NavLocation) -> Option<NavLocation> {
        while self.cursor > 0 {
            self.cursor -= 1;
            let loc = &self.entries[self.cursor];
            if !loc.same_line(current) {
                return Some(loc.clone());
            }
        }
        None
    }

    pub(crate) fn reset_cursor(&mut self) {
        self.cursor = self.entries.len();
    }
    pub(crate) fn remove_path(&mut self, path: &std::path::Path) {
        self.cursor -= self
            .entries
            .iter()
            .take(self.cursor)
            .filter(|loc| loc.path == path)
            .count();
        self.entries.retain(|loc| loc.path != path);
    }
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

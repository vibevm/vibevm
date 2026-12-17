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

    pub(crate) fn back(&mut self, current: NavLocation) -> Option<NavLocation> {
        let target = self.back.pop_back()?;
        self.forward.push(current);
        Some(target)
    }

    pub(crate) fn forward(&mut self, current: NavLocation) -> Option<NavLocation> {
        let target = self.forward.pop()?;
        self.back.push_back(current);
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

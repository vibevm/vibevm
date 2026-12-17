#![deny(unsafe_code)]

use std::ops::Range;

use ropey::Rope;

use crate::commands::tree::tui::ui::editor::search::{self, SearchOptions};

const OPTIONS: SearchOptions = SearchOptions {
    regex: false,
    case_sensitive: false,
};

pub(crate) fn find_matches_in_rope(rope: &Rope, query: &str) -> Vec<Range<usize>> {
    search::find_all(rope, query, OPTIONS).unwrap_or_default()
}

pub(crate) fn replace_all_in_rope(rope: &Rope, query: &str, replacement: &str) -> (String, usize) {
    search::replace_all(rope, query, replacement, OPTIONS).unwrap_or_else(|_| (rope.to_string(), 0))
}

pub(crate) struct MdSearchState {
    query: String,
    replacement: Option<String>,
    matches: Vec<Range<usize>>,
}

impl MdSearchState {
    pub(crate) fn new(query: impl Into<String>, replace: Option<&str>) -> Self {
        Self {
            query: query.into(),
            replacement: replace.map(str::to_owned),
            matches: Vec::new(),
        }
    }

    pub(crate) fn refresh(&mut self, rope: &Rope) {
        self.matches = find_matches_in_rope(rope, &self.query);
    }

    pub(crate) fn match_count(&self) -> usize {
        self.matches.len()
    }

    pub(crate) fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    pub(crate) fn next_after(&self, char_idx: usize) -> Option<Range<usize>> {
        let next = self.matches.partition_point(|hit| hit.start <= char_idx);
        self.matches
            .get(next)
            .or_else(|| self.matches.first())
            .cloned()
    }

    pub(crate) fn prev_before(&self, char_idx: usize) -> Option<Range<usize>> {
        let end = self.matches.partition_point(|hit| hit.start < char_idx);
        self.matches[..end]
            .last()
            .or_else(|| self.matches.last())
            .cloned()
    }
}

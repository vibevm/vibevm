#![deny(unsafe_code)]
//! Bounded per-document cache. Call invalidate_delta after edits and invalidate_all
//! when switching documents; a hit never reads the rope.

use std::{
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};

use ratatui_core::style::Style;
use ropey::Rope;

use super::{
    EditDelta,
    decorations::{DecorationSpan, RevealPolicy},
    wrap::{LaidOutLine, WrapMode},
};

struct CachedEntry {
    fingerprint: u64,
    tick: u64,
    layout: LaidOutLine,
}

pub(crate) struct LineLayoutCache {
    pub(super) page_marks: Option<bool>,
    capacity: usize,
    entries: HashMap<usize, CachedEntry>,
    // Tick -> line, so scrolling never scans the cache to find an eviction victim.
    recency: BTreeMap<u64, usize>,
    tick: u64,
    wrap_calls: usize,
}

impl LineLayoutCache {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            page_marks: None,
            capacity: capacity.max(1),
            entries: HashMap::new(),
            recency: BTreeMap::new(),
            tick: 0,
            wrap_calls: 0,
        }
    }

    pub(crate) fn reset_frame_stats(&mut self) {
        self.wrap_calls = 0;
    }

    pub(crate) fn wrap_calls_last_frame(&self) -> usize {
        self.wrap_calls
    }

    pub(crate) fn invalidate_line(&mut self, line: usize) {
        if let Some(entry) = self.entries.remove(&line) {
            self.recency.remove(&entry.tick);
        }
    }

    pub(crate) fn invalidate_all(&mut self) {
        self.entries.clear();
        self.recency.clear();
    }

    pub(crate) fn invalidate_delta(&mut self, delta: EditDelta) {
        let shifted = delta.old_end_line != delta.new_end_line;
        self.entries.retain(|&line, entry| {
            if line >= delta.start_line && (shifted || line <= delta.old_end_line) {
                self.recency.remove(&entry.tick);
                return false;
            }
            true
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_layout(
        &mut self,
        rope: &Rope,
        line: usize,
        spans: &[DecorationSpan],
        policy: RevealPolicy,
        active_ranges: &[Range<usize>],
        wrap: WrapMode,
        max_width: u16,
        tab_width: u16,
        base_style: Style,
    ) -> &LaidOutLine {
        let mut hasher = DefaultHasher::new();
        (
            self.page_marks,
            wrap,
            max_width,
            tab_width,
            policy,
            active_ranges,
            spans,
            base_style,
        )
            .hash(&mut hasher);
        let fingerprint = hasher.finish();
        self.tick += 1;
        if let Some(entry) = self.entries.get(&line) {
            self.recency.remove(&entry.tick);
        } else if self.entries.len() >= self.capacity
            && let Some((_, oldest)) = self.recency.pop_first()
        {
            self.entries.remove(&oldest);
        }
        self.recency.insert(self.tick, line);
        let entry = self
            .entries
            .entry(line)
            .and_modify(|entry| entry.tick = self.tick);
        let mut build = || {
            self.wrap_calls += 1;
            LaidOutLine::build_page(
                &rope.line(line).to_string(),
                spans,
                policy,
                active_ranges,
                wrap,
                max_width,
                tab_width,
                base_style,
                self.page_marks,
            )
        };
        let entry = entry.or_insert_with(|| CachedEntry {
            fingerprint,
            tick: self.tick,
            layout: build(),
        });
        if entry.fingerprint != fingerprint {
            entry.layout = build();
            entry.fingerprint = fingerprint;
        }
        &entry.layout
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;

#![deny(unsafe_code)]
//! Sparse transitions shared by Markdown decoration and image discovery.

use super::super::editor::EditDelta;
use ropey::Rope;
use std::borrow::Cow;

type State = Option<(char, usize)>;

// Shared by rendering, image discovery and syntax injection.
pub(super) fn next_fence(state: State, text: &str) -> State {
    let trimmed = text.trim_start_matches(' ');
    if text.len() - trimmed.len() > 3 {
        return state;
    }
    let Some(marker @ ('`' | '~')) = trimmed.chars().next() else {
        return state;
    };
    let count = trimmed.chars().take_while(|ch| *ch == marker).count();
    if count < 3 {
        return state;
    }
    match state {
        Some((old, n)) if old == marker && count >= n && trimmed[count..].trim().is_empty() => None,
        None if marker != '`' || !trimmed[count..].contains('`') => Some((marker, count)),
        _ => state,
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct FenceStateIndex {
    entries: Vec<(usize, State)>,
    // Exclusive end of the last repair, including any propagation past the edit.
    pub(super) scanned_until: usize,
}

impl FenceStateIndex {
    pub(super) fn from_rope(rope: &Rope) -> Self {
        let mut index = Self::default();
        let mut state = None;
        for (line, text) in rope.lines().enumerate() {
            state = index.scan(line, state, &Cow::from(text));
        }
        index.scanned_until = rope.len_lines();
        index
    }

    fn scan(&mut self, line: usize, state: State, text: &str) -> State {
        let after = next_fence(state, text);
        if after != state {
            self.entries.push((line, after));
        }
        after
    }

    pub(super) fn spans(&self, total: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.entries
            .chunks(2)
            .map(move |entries| (entries[0].0, entries.get(1).map_or(total, |e| e.0)))
    }
    // Syntax parsing requires a closing delimiter; layout also covers open blocks.
    pub(super) fn closed(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.entries
            .chunks_exact(2)
            .map(|pair| (pair[0].0, pair[1].0))
    }

    pub(super) fn fence_before(&self, line: usize) -> State {
        let end = self.entries.partition_point(|&(n, _)| n < line);
        self.entries[..end].last().and_then(|&(_, state)| state)
    }

    pub(super) fn update_delta(&mut self, rope: &Rope, delta: EditDelta) {
        let mut state = self.fence_before(delta.start_line);
        let mut old = self.fence_before(delta.old_end_line + 1);
        let end = self
            .entries
            .partition_point(|&(n, _)| n <= delta.old_end_line);
        let mut suffix = self.entries.split_off(end);
        self.entries
            .truncate(self.entries.partition_point(|&(n, _)| n < delta.start_line));
        for (line, _) in &mut suffix {
            *line = (*line - delta.old_end_line) + delta.new_end_line;
        }
        let mut remaining = suffix.into_iter().peekable();
        self.scanned_until = delta.start_line;
        for (line, text) in (delta.start_line..).zip(rope.lines_at(delta.start_line)) {
            // Identical incoming states on the unchanged suffix imply identical transitions.
            if line > delta.new_end_line && state == old {
                break;
            }
            if remaining.peek().is_some_and(|&(n, _)| n == line) {
                old = remaining.next().unwrap().1;
            }
            state = self.scan(line, state, &Cow::from(text));
            self.scanned_until = line + 1;
        }
        self.entries.extend(remaining);
    }
}

#[cfg(test)]
#[path = "w5_md_decor_tests.rs"]
mod w5_md_decor_tests;

impl FenceStateIndex {
    pub(super) fn block(&self, line: usize) -> Option<std::ops::Range<usize>> {
        let end = self.entries.partition_point(|&(n, _)| n <= line);
        let &(n, state) = self.entries.get(end.checked_sub(1)?)?;
        let i = if state.is_some() {
            end - 1
        } else if n == line {
            end.checked_sub(2)?
        } else {
            return None;
        };
        Some(self.entries[i].0..self.entries.get(i + 1).map_or(usize::MAX, |v| v.0 + 1))
    }
}

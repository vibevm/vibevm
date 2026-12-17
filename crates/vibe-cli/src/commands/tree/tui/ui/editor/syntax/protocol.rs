#![deny(unsafe_code)]

use super::{super::document::SpliceRecord, LanguageId};
use crate::commands::tree::tui::theme::SyntaxToken;
use ropey::Rope;
use std::{collections::BTreeMap, ops::Range, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DocKey {
    pub incarnation: u64,
    pub language: LanguageId,
    pub generation: u64,
    pub choice_epoch: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Demand {
    pub key: DocKey,
    pub version: u64,
    pub seq: u64,
}

pub(super) struct SyntaxRequest {
    pub demand: Demand,
    pub rope: Rope,
    pub edits: Vec<SpliceRecord>,
    pub visible: Range<usize>,
    pub epoch: u64,
}

pub(super) struct SyntaxReply {
    pub demand: Demand,
    pub cache: Option<SyntaxLineCache>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TokenRun {
    pub(crate) local_chars: Range<usize>,
    pub(crate) token: SyntaxToken,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxLineCache {
    pub(super) lines: BTreeMap<usize, Vec<TokenRun>>,
    pub(super) sampled: Arc<Vec<Option<SyntaxToken>>>,
}

pub(crate) type SyntaxCacheView = Arc<SyntaxLineCache>;

pub(super) fn content_end(rope: &Rope, line: usize) -> usize {
    let mut end = rope.line_to_char(line + 1);
    if line + 1 < rope.len_lines() {
        end -= 1;
        if end > rope.line_to_char(line) && rope.char(end) == '\n' && rope.char(end - 1) == '\r' {
            end -= 1;
        }
    }
    end
}

impl SyntaxLineCache {
    pub(crate) fn runs(&self, line: usize) -> &[TokenRun] {
        self.lines.get(&line).map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn summarize(&mut self, count: usize) {
        if self.sampled.len() != count {
            self.sampled = Arc::new(vec![None; count]);
        }
        for (&line, runs) in &self.lines {
            let mut weights = Vec::<(SyntaxToken, usize)>::new();
            for run in runs {
                if let Some((_, w)) = weights.iter_mut().find(|(t, _)| *t == run.token) {
                    *w += run.local_chars.len();
                } else {
                    weights.push((run.token, run.local_chars.len()));
                }
            }
            let dominant = weights.into_iter().max_by_key(|(_, w)| *w).map(|(t, _)| t);
            if self.sampled[line] != dominant {
                Arc::make_mut(&mut self.sampled)[line] = dominant;
            }
        }
    }

    fn shifted(&self, old: &Rope, new: &Rope, edits: &[SpliceRecord]) -> Self {
        let mut result = Self::default();
        let (before, after) = (old.len_lines(), new.len_lines());
        if self.sampled.is_empty() || before == after {
            result.sampled = self.sampled.clone();
            return result;
        }
        let pivot = edits
            .iter()
            .map(|e| old.char_to_line(e.start_char.min(old.len_chars())))
            .min()
            .unwrap_or(0)
            .min(self.sampled.len())
            .min(after);
        let mut sampled = vec![None; after];
        sampled[..pivot].copy_from_slice(&self.sampled[..pivot]);
        // Align the suffix at EOF; deletions skip source rows, insertions leave gaps.
        let src = (pivot + before.saturating_sub(after)).min(self.sampled.len());
        let dst = (pivot + after.saturating_sub(before)).min(after);
        let len = (self.sampled.len() - src).min(after - dst);
        sampled[dst..dst + len].copy_from_slice(&self.sampled[src..src + len]);
        result.sampled = Arc::new(sampled);
        result
    }

    // Journal overflow: retain the visible rows using the net line displacement.
    // This approximation is paint-only; the worker rebuilds the tree.
    pub(super) fn remap_gap(&self, old: &Rope, new: &Rope, visible: Range<usize>) -> Self {
        let mut result = self.shifted(old, new, &[]);
        for (&line, runs) in &self.lines {
            let row = (line + new.len_lines()).saturating_sub(old.len_lines());
            if row >= new.len_lines() || !visible.contains(&row) {
                continue;
            }
            let len = content_end(new, row) - new.line_to_char(row);
            let target = result.lines.entry(row).or_default();
            for run in runs {
                if run.local_chars.start < len {
                    target.push(TokenRun {
                        local_chars: run.local_chars.start..run.local_chars.end.min(len),
                        token: run.token,
                    });
                }
            }
        }
        result
    }

    /// Translate surviving scalar intervals through the chain before splitting on
    /// the final rope's logical lines. No intermediate rope snapshots are needed.
    pub(super) fn remap(
        &self,
        old: &Rope,
        new: &Rope,
        edits: &[SpliceRecord],
        visible: Range<usize>,
    ) -> Self {
        let mut result = self.shifted(old, new, edits);
        let start = visible.start.saturating_sub(8);
        let end = visible.end.saturating_add(8).min(new.len_lines());
        for (&line, runs) in &self.lines {
            let base = old.line_to_char(line);
            for run in runs {
                let mut a = base + run.local_chars.start;
                let mut b = base + run.local_chars.end;
                for e in edits {
                    if b <= e.start_char {
                        continue;
                    }
                    if a >= e.old_end_char {
                        a = a - e.old_end_char + e.new_end_char;
                    } else if a >= e.start_char {
                        a = e.start_char;
                    }
                    b = b.saturating_sub(e.old_end_char) + e.new_end_char;
                }
                if a >= b || b > new.len_chars() {
                    continue;
                }
                for row in new.char_to_line(a).max(start)..(new.char_to_line(b) + 1).min(end) {
                    let offset = new.line_to_char(row);
                    let from = a.saturating_sub(offset);
                    let to = b.min(content_end(new, row)).saturating_sub(offset);
                    if from < to {
                        result.lines.entry(row).or_default().push(TokenRun {
                            local_chars: from..to,
                            token: run.token,
                        });
                    }
                }
            }
        }
        result
    }
}

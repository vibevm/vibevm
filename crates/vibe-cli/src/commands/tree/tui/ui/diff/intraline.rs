#![deny(unsafe_code)]
use super::{DiffDocument, WhitespaceMode, myers};
use std::{collections::HashMap, ops::Range};
type Spans = Vec<Range<usize>>;
#[derive(Default)]
pub(super) struct WordCache {
    pub entries: HashMap<(u64, usize, &'static str), [Spans; 2]>,
}
impl WordCache {
    pub fn get(&mut self, doc: &DiffDocument, id: usize) -> &[Spans; 2] {
        if self.entries.len() >= 1024 {
            self.entries.clear();
        }
        self.entries
            .entry((doc.rev, id, doc.whitespace.label()))
            .or_insert_with(|| {
                let p = doc.pairs[id];
                let (Some(a), Some(b)) = (p.old_idx, p.new_idx) else {
                    return Default::default();
                };
                changed(&doc.old[a].text, &doc.new[b].text, doc.whitespace)
            })
    }
}
fn tokens(text: &str, mode: WhitespaceMode) -> Vec<(usize, &str)> {
    let text = if mode == WhitespaceMode::Trailing {
        text.trim_end()
    } else {
        text
    };
    let class = |c: char| {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    };
    let mut start = 0;
    let mut prev = 0;
    let mut out = vec![];
    for (i, c) in text.char_indices() {
        let kind = class(c);
        if i > 0 && kind != prev {
            if mode != WhitespaceMode::All || prev != 0 {
                out.push((start, &text[start..i]));
            }
            start = i;
        }
        prev = kind;
    }
    if start < text.len() && (mode != WhitespaceMode::All || prev != 0) {
        out.push((start, &text[start..]));
    }
    out
}
pub(super) fn changed(old: &str, new: &str, mode: WhitespaceMode) -> [Spans; 2] {
    // Bound worst-case work on pathological single-line inputs.
    if old.len().max(new.len()) > 16384 {
        return [vec![0..old.len()], vec![0..new.len()]];
    }
    let a = tokens(old, mode);
    let b = tokens(new, mode);
    let keys = |v: &[(usize, &str)]| v.iter().map(|t| t.1.to_owned()).collect::<Vec<_>>();
    let mut out = [vec![], vec![]];
    let mut prev = [0, 0];
    let pairs = if a.len().max(b.len()) > 1024 {
        vec![]
    } else {
        myers::matches(&keys(&a), &keys(&b))
    };
    for (i, j) in pairs.into_iter().chain([(a.len(), b.len())]) {
        for (k, v, end) in [(0, &a, i), (1, &b, j)] {
            if end > prev[k] {
                let last = v[end - 1];
                out[k].push(v[prev[k]].0..last.0 + last.1.len());
            }
            prev[k] = end + 1;
        }
    }
    out
}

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
pub(crate) fn changed(old: &str, new: &str, mode: WhitespaceMode) -> [Spans; 2] {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PairedChange {
    pub old_bytes: Range<usize>,
    pub new_bytes: Range<usize>,
}

fn lexical<'a>(
    text: &'a str,
    mode: WhitespaceMode,
    runs: Option<&[Range<usize>]>,
) -> Vec<(usize, &'a str)> {
    let Some(runs) = runs else {
        return tokens(text, mode);
    };
    let mut pos = 0;
    let mut out = Vec::new();
    let limit = if mode == WhitespaceMode::Trailing {
        text.trim_end().len()
    } else {
        text.len()
    };
    let gap_mode = if mode == WhitespaceMode::All {
        mode
    } else {
        WhitespaceMode::None
    };
    let gap = |start, end| {
        tokens(&text[start..end], gap_mode)
            .into_iter()
            .map(move |(i, t)| (start + i, t))
    };
    for r in runs {
        if r.is_empty() || r.start < pos || text.get(r.clone()).is_none() {
            return tokens(text, mode);
        }
        out.extend(gap(pos.min(limit), r.start.min(limit)));
        if r.start < limit {
            let t = &text[r.start..r.end.min(limit)];
            if mode == WhitespaceMode::All && t.contains(char::is_whitespace) {
                out.extend(gap(r.start, r.end));
            } else {
                out.push((r.start, t));
            }
        }
        pos = r.end;
    }
    out.extend(gap(pos.min(limit), limit));
    out
}

pub(crate) fn paired_changed(
    old: &str,
    new: &str,
    mode: WhitespaceMode,
    old_tokens: Option<&[Range<usize>]>,
    new_tokens: Option<&[Range<usize>]>,
) -> Vec<PairedChange> {
    if old.len().max(new.len()) > 16384 {
        return vec![PairedChange {
            old_bytes: 0..old.len(),
            new_bytes: 0..new.len(),
        }];
    }
    let a = lexical(old, mode, old_tokens);
    let b = lexical(new, mode, new_tokens);
    let keys = |v: &[(usize, &str)]| v.iter().map(|t| t.1.to_owned()).collect::<Vec<_>>();
    let matches = if a.len().max(b.len()) > 1024 {
        vec![]
    } else {
        myers::matches(&keys(&a), &keys(&b))
    };
    let gap = |v: &[(usize, &str)], start: usize, end: usize| {
        let stop = if end == 0 {
            0
        } else {
            v[end - 1].0 + v[end - 1].1.len()
        };
        if start == end {
            stop..stop
        } else {
            v[start].0..stop
        }
    };
    let mut out = Vec::new();
    let (mut x, mut y) = (0, 0);
    for (i, j) in matches.into_iter().chain([(a.len(), b.len())]) {
        if i != x || j != y {
            out.push(PairedChange {
                old_bytes: gap(&a, x, i),
                new_bytes: gap(&b, y, j),
            });
        }
        (x, y) = (i + 1, j + 1);
    }
    out
}

#[cfg(test)]
mod paired_tests {
    use super::*;
    #[test]
    fn anchors_and_grammar() {
        let raw = |a: &str, b: &str| paired_changed(a, b, WhitespaceMode::None, None, None);
        assert_eq!(
            raw("fn_name:x\r\n", "fn_name\r\n"),
            [PairedChange {
                old_bytes: 7..9,
                new_bytes: 7..7
            }]
        );
        assert_eq!(raw("a", "😀a")[0].old_bytes, 0..0);
        assert_eq!(raw("e\u{301}", "e")[0].old_bytes, 1..3);
        let run = [0..5];
        assert_eq!(
            paired_changed(
                "&amp; x",
                "&alt; x",
                WhitespaceMode::None,
                Some(&run),
                Some(&run)
            )[0]
            .new_bytes,
            0..5
        );
        for bad in [vec![1..2], vec![0..99], vec![0..4, 0..4]] {
            assert_eq!(
                paired_changed("😀a", "a", WhitespaceMode::None, Some(&bad), None),
                raw("😀a", "a")
            );
        }
        assert_eq!(raw(&"a".repeat(16385), "a")[0].new_bytes, 0..1);
        assert_eq!(raw(&"a ".repeat(513), "a")[0].old_bytes, 0..1026);
    }
}

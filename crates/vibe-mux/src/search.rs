#![deny(unsafe_code)]
//! Client-owned search. Coordinates count history first, then viewport rows.
use crate::term::Grid;
use icu_normalizer::ComposingNormalizer;
use unicode_segmentation::UnicodeSegmentation;

pub const QUERY_BYTES: usize = 2048;
pub const MATCH_LIMIT: usize = 10_000;
pub type Span = (usize, usize, usize);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchError {
    QueryTooLong,
    InvalidRegex,
}

#[derive(Default, Debug)]
pub struct PaneSearch {
    pub query: String,
    pub case_sensitive: bool,
    pub regex: bool,
    pub matches: Vec<Span>,
    pub active: Option<usize>,
    pub overflow: bool,
}
fn normalized(s: &str, sensitive: bool) -> String {
    let nfc = ComposingNormalizer::new_nfc();
    let text = nfc.normalize(s);
    if sensitive {
        text.into_owned()
    } else {
        nfc.normalize(&text.to_lowercase().replace('ς', "σ"))
            .into_owned()
    }
}
impl PaneSearch {
    pub fn clear(&mut self) {
        self.query.clear();
        self.matches.clear();
        self.active = None;
        self.overflow = false;
    }
    pub fn update(
        &mut self,
        grid: &Grid,
        query: &str,
        sensitive: bool,
        regex: bool,
    ) -> Result<(), SearchError> {
        self.clear();
        self.case_sensitive = sensitive;
        self.regex = regex;
        if query.len() > QUERY_BYTES {
            return Err(SearchError::QueryTooLong);
        }
        if query.is_empty() {
            return Ok(());
        }
        self.query.push_str(query);
        let pattern = if regex {
            query.to_owned()
        } else {
            regex::escape(&normalized(query, sensitive))
        };
        let re = regex::RegexBuilder::new(&pattern)
            .case_insensitive(regex && !sensitive)
            .build()
            .map_err(|_| SearchError::InvalidRegex)?;
        let mut raw = String::new();
        let mut cols = Vec::new();
        let mut line = String::new();
        let mut boundaries = Vec::new();
        for (row_index, row) in grid.history.iter().chain(&grid.rows).enumerate() {
            raw.clear();
            cols.clear();
            line.clear();
            boundaries.clear();
            for (col, cell) in row.cells.iter().enumerate() {
                if cell.continuation {
                    continue;
                }
                cols.push((raw.len(), col));
                if cell.text.is_empty() {
                    raw.push(' ')
                } else {
                    raw.push_str(&cell.text)
                }
            }
            for (i, g) in raw.grapheme_indices(true) {
                if let Ok(k) = cols.binary_search_by_key(&i, |&(offset, _)| offset) {
                    boundaries.push((line.len(), cols[k].1));
                }
                if regex || (sensitive && g.is_ascii()) {
                    line.push_str(g)
                } else if g.is_ascii() {
                    line.push(g.as_bytes()[0].to_ascii_lowercase() as char);
                    if g.len() > 1 {
                        line.push_str(&g[1..])
                    }
                } else {
                    line.push_str(&normalized(g, sensitive))
                }
            }
            boundaries.push((line.len(), row.cells.len()));
            let col = |pos| {
                boundaries
                    .binary_search_by_key(&pos, |&(offset, _)| offset)
                    .ok()
                    .map(|k| boundaries[k].1)
            };
            for hit in re.find_iter(&line).filter(|m| !m.is_empty()) {
                if let (Some(a), Some(b)) = (col(hit.start()), col(hit.end())) {
                    if self.matches.len() == MATCH_LIMIT {
                        self.overflow = true;
                        return Ok(());
                    }
                    self.matches.push((row_index, a, b));
                }
            }
        }
        self.active = (!self.matches.is_empty()).then_some(0);
        Ok(())
    }
    pub fn step(&mut self, previous: bool) -> Option<Span> {
        let i = self.active?;
        let n = self.matches.len();
        let index = if previous {
            (i + n - 1) % n
        } else {
            (i + 1) % n
        };
        self.active = Some(index);
        Some(self.matches[index])
    }
    pub fn counter(&self) -> String {
        match self.active {
            Some(i) => format!("{}/{}", i + 1, self.matches.len()),
            None if self.overflow => format!("{}+", self.matches.len()),
            None => "0".into(),
        }
    }
}
#[test]
fn history_clusters_and_invalid_edits() {
    let mut term = crate::term::Terminal::new(20, 2, 20);
    term.feed("A\u{30a}\r\nΣς\r\n김".as_bytes());
    let mut s = PaneSearch::default();
    let grid = term.grid();
    for (q, n) in [("å", 1), ("σ", 2), ("기", 0), ("김", 1)] {
        s.update(grid, q, false, false).unwrap();
        assert_eq!(s.matches.len(), n, "{q}");
    }
    assert_eq!(s.counter(), "1/1");
    assert_eq!(s.step(true), Some((2, 0, 2)));
    assert_eq!(
        s.update(grid, "[", false, true),
        Err(SearchError::InvalidRegex)
    );
    assert_eq!(s.counter(), "0");
    assert_eq!(s.active, None);
    assert_eq!(
        s.update(grid, &"ё".repeat(1025), false, false),
        Err(SearchError::QueryTooLong)
    );
}

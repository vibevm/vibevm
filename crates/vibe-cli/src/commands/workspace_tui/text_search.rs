#![deny(unsafe_code)]
//! Unicode code point ranges always refer to the unmodified source.
use std::{collections::HashMap, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
pub const LIMIT: usize = 2048;
#[derive(Default, Clone, Copy)]
pub struct Options {
    pub sensitive: bool,
    pub variants: bool,
    pub word: bool,
}
fn fold(g: &str, o: Options, out: &mut String) {
    if o.sensitive {
        out.push_str(g);
        return;
    }
    for c in g.chars().flat_map(char::to_lowercase) {
        out.push(match c {
            'ς' => 'σ',
            '‘' | '’' | '‚' | '‛' | '′' | '‵' if o.variants => '\'',
            '“' | '”' | '„' | '‟' | '″' | '‶' if o.variants => '"',
            '\u{307}' if o.variants && out.ends_with('i') => continue,
            _ => c,
        });
    }
}
fn word(g: &str) -> bool {
    !g.contains('\u{20e3}') && g.starts_with(|c: char| c.is_alphanumeric() || c == '_')
}
pub fn find(text: &str, q: &str, o: Options) -> Vec<Range<usize>> {
    if q.is_empty() || q.len() > LIMIT {
        return vec![];
    }
    let mut needle = String::new();
    for g in q.graphemes(true) {
        fold(g, o, &mut needle)
    }
    let mut hay = String::new();
    let mut map = Vec::new();
    let mut i = 0;
    for g in text.graphemes(true) {
        map.push((hay.len(), i, word(g)));
        i += g.chars().count();
        fold(g, o, &mut hay)
    }
    map.push((hay.len(), i, false));
    let index = |offset| map.binary_search_by_key(&offset, |v| v.0).ok();
    hay.match_indices(&needle)
        .filter_map(|(start, _)| {
            let a = index(start)?;
            let b = index(start + needle.len())?;
            if o.word && ((a > 0 && map[a - 1].2) || map[b].2) {
                return None;
            }
            Some(map[a].1..map[b].1)
        })
        .collect()
}
#[derive(Default, Debug)]
pub struct Highlights {
    pub ranges: Vec<Range<usize>>,
    pub active: Option<usize>,
}
impl Highlights {
    pub fn step(&mut self, back: bool) -> Option<&Range<usize>> {
        let n = self.ranges.len();
        if n == 0 {
            return None;
        }
        let i = match (self.active, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + 1) % n,
        };
        self.active = Some(i);
        self.ranges.get(i)
    }
}
pub type Union = HashMap<String, Highlights>;
/// None marks a rejected subtree and prevents hits straddling its edges.
pub fn styled<'a>(
    parts: impl IntoIterator<Item = Option<&'a str>>,
    q: &str,
    o: Options,
) -> Highlights {
    let mut h = Highlights::default();
    if q.is_empty() || q.len() > LIMIT {
        return h;
    }
    let mut base = 0;
    let mut s = String::new();
    for part in parts.into_iter().chain([None]) {
        if let Some(part) = part {
            s.push_str(part)
        } else {
            h.ranges.extend(
                find(&s, q, o)
                    .into_iter()
                    .map(|r| base + r.start..base + r.end),
            );
            base += s.chars().count();
            s.clear()
        }
    }
    h.active = (!h.ranges.is_empty()).then_some(0);
    h
}
#[test]
fn offsets_and_instances() {
    let o = Options {
        variants: true,
        ..Default::default()
    };
    for (t, q) in [
        ("‘İ′", "'i'"),
        ("'i'", "′İ’"),
        ("i\u{307}", "İ"),
        ("ς", "Σ"),
    ] {
        assert_eq!(find(t, q, o), vec![0..t.chars().count()])
    }
    assert_eq!(find("σς", "ς", Options::default()), vec![0..1, 1..2]);
    assert_eq!(find("Привет мир", "мир", o), vec![7..10]);
    assert_eq!(find("😀abc", "abc", o), vec![1..4]);
    assert_eq!(
        styled(
            [Some("😀"), None, Some("Ж"), Some("e\u{301}")],
            "e\u{301}",
            o
        )
        .ranges,
        vec![2..4]
    );
    assert!(find("e\u{301}x", "x", Options { word: true, ..o }).is_empty());
    let mut all = Union::new();
    for k in ["a", "b"] {
        all.insert(
            k.into(),
            styled(
                [Some("a"), Some("bab"), None, Some("a"), None, Some("b")],
                "ab",
                o,
            ),
        );
    }
    assert_eq!(all.get_mut("a").unwrap().step(false), Some(&(2..4)));
    all.remove("a");
    assert_eq!(all["b"].active, Some(0));
}

/// Convert fuzzy matchers' byte boundaries once when producing a title match.
pub(super) fn title_ranges(title: &str, ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if ranges.is_empty() || title.is_ascii() {
        return ranges;
    }
    let offsets: Vec<_> = title
        .char_indices()
        .map(|(i, _)| i)
        .chain([title.len()])
        .collect();
    ranges
        .into_iter()
        .filter_map(|(a, b)| {
            Some((
                offsets.binary_search(&a).ok()?,
                offsets.binary_search(&b).ok()?,
            ))
        })
        .collect()
}

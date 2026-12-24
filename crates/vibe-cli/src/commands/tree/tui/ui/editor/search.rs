#![deny(unsafe_code)]
//! Streaming document search. Only the regex engine works in byte offsets.

use std::ops::Range;

use regex_cursor::{Input, engines::meta::Regex, regex_automata::util::syntax::Config};
use ropey::Rope;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SearchOptions {
    pub(crate) regex: bool,
    pub(crate) case_sensitive: bool,
}

fn compile(query: &str, opts: SearchOptions) -> Result<Option<Regex>, String> {
    if query.len() > crate::commands::workspace_tui::text_search::LIMIT {
        return Err("Query exceeds 2048 bytes".into());
    }
    if query.is_empty() {
        return Ok(None);
    }
    let mut literal = String::new();
    let pattern = if opts.regex {
        query
    } else {
        for ch in query.chars() {
            if r"\.^$|?*+()[]{}".contains(ch) {
                literal.push('\\');
            }
            literal.push(ch);
        }
        &literal
    };
    Ok(Some(
        Regex::builder()
            .syntax(Config::new().case_insensitive(!opts.case_sensitive))
            .build(pattern)
            .map_err(|err| err.to_string())?,
    ))
}
fn matches<'a>(
    rope: &'a Rope,
    regex: &'a Option<Regex>,
) -> impl Iterator<Item = Range<usize>> + 'a {
    // Input adapts the slice to a bidirectional RopeyCursor over its chunks.
    regex.iter().flat_map(move |re| {
        re.find_iter(Input::new(rope.slice(..)))
            .map(move |m| rope.byte_to_char(m.start())..rope.byte_to_char(m.end()))
    })
}

pub(crate) fn find_all(
    rope: &Rope,
    query: &str,
    opts: SearchOptions,
) -> Result<Vec<Range<usize>>, String> {
    Ok(matches(rope, &compile(query, opts)?).collect())
}

pub(crate) fn find_next(
    rope: &Rope,
    query: &str,
    from_char: usize,
    opts: SearchOptions,
) -> Result<Option<Range<usize>>, String> {
    let mut first = None;
    for hit in matches(rope, &compile(query, opts)?) {
        if hit.start >= from_char {
            return Ok(Some(hit));
        }
        first.get_or_insert(hit);
    }
    Ok(first)
}

pub(crate) fn find_prev(
    rope: &Rope,
    query: &str,
    before_char: usize,
    opts: SearchOptions,
) -> Result<Option<Range<usize>>, String> {
    let mut last = None;
    let mut previous = None;
    for hit in matches(rope, &compile(query, opts)?) {
        if hit.start < before_char {
            previous = Some(hit);
        } else if previous.is_some() {
            break;
        } else {
            last = Some(hit);
        }
    }
    Ok(previous.or(last))
}

pub(crate) fn replace_all(
    rope: &Rope,
    query: &str,
    replacement: &str,
    opts: SearchOptions,
) -> Result<(String, usize), String> {
    let mut result = String::with_capacity(rope.len_bytes());
    let mut count = 0;
    let mut start = 0;
    for hit in matches(rope, &compile(query, opts)?) {
        result.extend(rope.slice(start..hit.start).chunks());
        result.push_str(replacement);
        start = hit.end;
        count += 1;
    }
    result.extend(rope.slice(start..).chunks());
    Ok((result, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_across_chunks_uses_char_offsets_and_wraps() {
        let query = format!("[{}]+", "é".repeat(1000));
        let rope = Rope::from_str(&format!("🦀{query}!"));
        let opts = SearchOptions::default();
        assert!(find_all(&rope, &"é".repeat(1025), opts).is_err());
        assert_eq!(
            find_all(&Rope::from_str("ςΣ"), "σ", opts).unwrap(),
            vec![0..1, 1..2]
        );
        assert_eq!(find_next(&rope, &query, 2, opts).unwrap(), Some(1..1004));
        assert_eq!(find_prev(&rope, &query, 1, opts).unwrap(), Some(1..1004));
        assert_eq!(
            replace_all(&rope, &query, "$", opts).unwrap(),
            ("🦀$!".into(), 1)
        );
    }
}

#![deny(unsafe_code)]
use std::collections::HashMap;
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub struct Format {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub link: bool,
    pub code: bool,
    pub math: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Node<'a> {
    Text(&'a str, Format),
    Break(Format),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Block<'a> {
    Paragraph(Vec<Node<'a>>),
    Code { language: &'a str, body: &'a str },
    Callout(&'a str, Vec<Node<'a>>),
    Blank,
}

pub(super) fn lines(mut s: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if s.is_empty() {
            return None;
        }
        let end = s.find(['\r', '\n']).map_or(s.len(), |i| {
            i + if s[i..].starts_with("\r\n") { 2 } else { 1 }
        });
        let line = &s[..end];
        s = &s[end..];
        Some(line)
    })
}
fn unline(s: &str) -> &str {
    s.strip_suffix("\r\n")
        .or_else(|| s.strip_suffix(['\n', '\r']))
        .unwrap_or(s)
}
pub(super) fn fence(line: &str) -> Option<(char, usize, &str)> {
    let s = line.trim_start_matches(' ');
    if line.len() - s.len() > 3 {
        return None;
    }
    let marker = s.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = s.chars().take_while(|c| *c == marker).count();
    let info = s[n..].trim();
    if n < 3
        || (marker == '`' && info.contains('`'))
        || info.starts_with("https://")
        || info.starts_with("http://")
    {
        return None;
    }
    Some((marker, n, info))
}
pub fn callout(line: &str) -> Option<&str> {
    let name = line
        .trim()
        .strip_prefix('>')?
        .trim()
        .strip_prefix("[!")?
        .strip_suffix(']')?;
    matches!(name, "NOTE" | "TIP" | "IMPORTANT" | "WARNING" | "CAUTION").then_some(name)
}
/// Input is already sanitized. Borrow line ranges so even very long paragraphs
/// have flat storage, including formatting that crosses a line boundary.
pub fn blocks(text: &str, single: bool) -> Vec<Block<'_>> {
    let mut rows = lines(text).peekable();
    let mut result = Vec::new();
    let mut pos = 0;
    while let Some(line) = rows.next() {
        let start = pos;
        pos += line.len();
        if let Some((marker, n, info)) = fence(line) {
            let first = pos;
            let mut end = first;
            for row in rows.by_ref() {
                pos += row.len();
                if fence(row).is_some_and(|(m, k, i)| m == marker && k >= n && i.is_empty()) {
                    break;
                }
                end = pos
            }
            result.push(Block::Code {
                language: info.split_whitespace().next().unwrap_or_default(),
                body: unline(&text[first..end]),
            });
            continue;
        }
        if line.trim().is_empty() {
            result.push(Block::Blank);
            continue;
        }
        if let Some(kind) = callout(line) {
            let mut nodes = Vec::new();
            while let Some(row) = rows.next_if(|s| s.trim_start().starts_with('>')) {
                pos += row.len();
                if !nodes.is_empty() {
                    nodes.push(Node::Break(Format::default()))
                }
                nodes.extend(phrasing(unline(row.trim_start()[1..].trim_start()), single))
            }
            result.push(Block::Callout(kind, nodes));
            continue;
        }
        if line.starts_with("    ") || line.trim_start_matches(' ').starts_with('\t') {
            result.push(Block::Code {
                language: "",
                body: unline(line),
            });
            continue;
        }
        while let Some(row) =
            rows.next_if(|s| !s.trim().is_empty() && fence(s).is_none() && callout(s).is_none())
        {
            pos += row.len()
        }
        result.push(Block::Paragraph(phrasing(
            unline(&text[start..pos]),
            single,
        )))
    }
    result
}
fn boundary(c: char) -> bool {
    !c.is_alphanumeric()
        || matches!(c,'\u{3040}'..='\u{9fff}'|'\u{ac00}'..='\u{d7ff}'|'\u{20000}'..='\u{323af}')
}
fn url_len(s: &str) -> usize {
    s.find(|c: char| c.is_whitespace() || "。！？、，；：）】」》<>".contains(c))
        .unwrap_or(s.len())
}
// Delimiter matches are recorded by byte position, never by recursive descent.
pub fn phrasing(s: &str, single: bool) -> Vec<Node<'_>> {
    let mut pairs = HashMap::new();
    let mut pending = HashMap::new();
    let mut literals = HashMap::new();
    let mut i = 0;
    while i < s.len() {
        let tail = &s[i..];
        let c = tail.chars().next().unwrap();
        if c == '\\' && tail.as_bytes().get(1).is_some_and(u8::is_ascii_punctuation) {
            i += 2;
            continue;
        }
        if c == '$'
            && let Some((body, _)) = tail[1..].split_once('$')
            && super::math::expression(body).is_some()
        {
            literals.insert(i, (1, body.len(), true));
            i += body.len() + 2;
            continue;
        }
        if (tail.starts_with("http://") || tail.starts_with("https://")) && !s[..i].ends_with("](")
        {
            let len = url_len(tail);
            let n = tail[..len].trim_end_matches('~').len();
            literals.insert(i, (0, n, false));
            i += n;
            continue;
        }
        if !matches!(c, '*' | '_' | '~' | '`') {
            i += c.len_utf8();
            continue;
        }
        let n = tail.chars().take_while(|v| *v == c).count();
        let at = i;
        i += n;
        if c == '`' {
            if let Some(len) = tail[n..].find(&tail[..n]) {
                literals.insert(at, (n, len, false));
                i += len + n
            }
            continue;
        }
        if n > 2 || (c == '~' && n == 1 && !single) {
            continue;
        }
        let before = s[..at].chars().next_back().unwrap_or(' ');
        let after = s[i..].chars().next().unwrap_or(' ');
        let key = (c, n);
        if !before.is_whitespace()
            && boundary(after)
            && !(c == '_'
                && n == 2
                && after == '.'
                && s[i + 1..].starts_with(char::is_alphanumeric))
            && let Some(open) = pending.remove(&key)
        {
            pairs.insert(open, (key, true));
            pairs.insert(at, (key, false));
        } else if boundary(before)
            && !after.is_whitespace()
            && !(c == '*' && matches!(after, '.' | '/'))
            && before != '/'
        {
            pending.insert(key, at);
        }
    }
    let mut out = Vec::new();
    let mut f = Format::default();
    i = 0;
    let mut start = 0;
    while i < s.len() {
        let tail = &s[i..];
        let c = tail.chars().next().unwrap();
        if !pairs.contains_key(&i) && !literals.contains_key(&i) && !matches!(c, '\r' | '\n') {
            i += c.len_utf8();
            continue;
        }
        if start < i {
            out.push(Node::Text(&s[start..i], f))
        }
        if let Some(&((marker, n), on)) = pairs.get(&i) {
            match (marker, n) {
                ('~', _) => f.strike = on,
                (_, 1) => f.italic = on,
                _ => f.bold = on,
            }
            i += n
        } else if let Some(&(skip, len, math)) = literals.get(&i) {
            out.push(Node::Text(
                &tail[skip..skip + len],
                Format {
                    link: skip == 0,
                    code: skip != 0 && !math,
                    math,
                    ..f
                },
            ));
            i += 2 * skip + len
        } else {
            out.push(Node::Break(f));
            i += if tail.starts_with("\r\n") { 2 } else { 1 }
        }
        start = i;
    }
    if start < s.len() {
        out.push(Node::Text(&s[start..], f))
    }
    out
}

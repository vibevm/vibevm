#![deny(unsafe_code)]
use super::{
    Node,
    blocks::{fence, lines},
    phrasing,
};
use std::collections::HashSet;

fn prefix(mut s: &str) -> &str {
    s = s.trim();
    while let Some(rest) = s.strip_prefix('>') {
        s = rest.trim_start()
    }
    let heading = s.trim_start_matches('#');
    if (1..=6).contains(&(s.len() - heading.len())) && heading.starts_with(' ') {
        s = heading.trim();
        let end = s.trim_end_matches('#');
        if end.ends_with(' ') {
            s = end.trim_end()
        }
    }
    let digits = s.trim_start_matches(|c: char| c.is_ascii_digit());
    if digits.len() < s.len() && (digits.starts_with(". ") || digits.starts_with(") "))
        || ["- ", "+ ", "* "].iter().any(|m| s.starts_with(m))
    {
        s = digits[2..].trim_start();
        if ["[ ] ", "[x] ", "[X] "].iter().any(|m| s.starts_with(m)) {
            s = &s[4..]
        }
    }
    s
}
fn definition(line: &str) -> Option<&str> {
    line.trim_start()
        .strip_prefix('[')?
        .split_once("]:")
        .map(|(name, _)| name)
}
fn plain_inline(line: &str, refs: &HashSet<String>, table: bool) -> String {
    let mut labels = Vec::new();
    let mut omit = vec![false; line.len()];
    let mut i = 0;
    let mut windows = false;
    let mut broken = false;
    while i < line.len() {
        let tail = &line[i..];
        let c = tail.chars().next().unwrap();
        if c.is_whitespace() {
            windows = false
        }
        if tail.as_bytes().get(1..3) == Some(b":\\") {
            windows = true
        }
        if c == '\\' && !windows && tail.as_bytes().get(1).is_some_and(u8::is_ascii_punctuation) {
            i += 2;
            continue;
        }
        if c == '[' {
            labels.push(i)
        } else if c == ']'
            && let Some(start) = labels.pop()
        {
            let mut end = None;
            if tail.starts_with("](") && !broken {
                end = if tail.starts_with("](<") {
                    tail.find(">)").map(|j| j + 2)
                } else {
                    super::carousel::paired(&tail[2..], '(', ')').map(|j| j + 2)
                };
                broken = end.is_none()
            } else if tail.starts_with("][")
                && let Some(n) = tail[2..].find([']', '['])
                && tail.as_bytes()[2 + n] == b']'
            {
                end = Some(n + 3)
            } else if !refs.is_empty()
                && i - start <= 1000
                && refs.contains(&line[start + 1..i].to_lowercase())
            {
                end = Some(1)
            }
            if let Some(len) = end {
                omit[i..i + len].fill(true);
                omit[start] = true;
                if start > 0 && line.as_bytes()[start - 1] == b'!' {
                    omit[start - 1] = true
                }
                i += len;
                continue;
            }
        }
        if c == '`' {
            let n = tail.bytes().take_while(|b| *b == 96).count();
            if let Some(len) = tail[n..].find(&tail[..n]) {
                i += len + n * 2;
                continue;
            }
            break;
        }
        i += c.len_utf8();
    }
    let mut out = String::new();
    for (i, c) in line.char_indices() {
        if !omit[i] {
            out.push(if table && c == '|' { ' ' } else { c })
        }
    }
    out
}
fn unescape(s: &str, out: &mut String) {
    let mut chars = s.chars().peekable();
    let mut windows = false;
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            windows = false
        }
        if c == ':' && prev.is_ascii_alphabetic() && chars.peek() == Some(&'\\') {
            windows = true
        }
        if c != '\\' || windows || !chars.peek().is_some_and(char::is_ascii_punctuation) {
            out.push(c)
        } else {
            out.push(chars.next().unwrap())
        }
        prev = c
    }
}
pub fn plain_text(input: &str) -> String {
    let refs: HashSet<_> = lines(input)
        .filter_map(definition)
        .map(str::to_lowercase)
        .collect();
    let mut rows = Vec::new();
    let mut code = None;
    let mut body = String::new();
    for raw in lines(input) {
        let line = raw.trim_end_matches(['\r', '\n']);
        if let Some((marker, n)) = code {
            if fence(line).is_some_and(|(m, k, i)| m == marker && k >= n && i.is_empty()) {
                code = None;
                rows.push(body.trim_end_matches(['\r', '\n']).to_string());
                body.clear()
            } else {
                body.push_str(raw)
            }
            continue;
        }
        if let Some((m, n, _)) = fence(line) {
            code = Some((m, n));
            continue;
        }
        if definition(line).is_some() {
            continue;
        }
        let line = prefix(line);
        if line.is_empty() || (line.len() >= 3 && line.chars().all(|c| "-_* =|:".contains(c))) {
            continue;
        }
        let table = line.starts_with('|') || line.contains(" | ");
        let mut row = String::new();
        let clean = plain_inline(line, &refs, table);
        for node in phrasing(&clean, false) {
            if let Node::Text(s, f) = node {
                if f.code || f.math || f.link {
                    row.push_str(s)
                } else {
                    unescape(s, &mut row)
                }
            }
        }
        rows.push(if table {
            row.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            row
        })
    }
    if !body.is_empty() {
        rows.push(body)
    }
    rows.join(" ")
}

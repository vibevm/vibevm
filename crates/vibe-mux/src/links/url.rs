#![deny(unsafe_code)]
use std::ops::Range;
pub fn scheme(s: &str) -> bool {
    s.get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || s.get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}
fn authority(s: &str) -> Option<&str> {
    let a = s
        .split_once("://")?
        .1
        .split(['/', '?', '#'])
        .next()?
        .rsplit('@')
        .next()?;
    let (host, tail) = if a.starts_with('[') {
        let i = a.find(']')?;
        a[1..i].parse::<std::net::Ipv6Addr>().ok()?;
        a.split_at(i + 1)
    } else {
        let h = a.split(':').next()?;
        if h.trim_matches('.').is_empty() || h.contains(['[', ']', '(', ')', ',']) {
            return None;
        }
        a.split_at(h.len())
    };
    if !tail.is_empty() {
        tail.strip_prefix(':')?.parse::<u16>().ok()?;
    }
    Some(host)
}
/// Ranges are UTF-8 byte offsets. The grid index maps them to cell coordinates.
pub fn scan(line: &str) -> Vec<(Range<usize>, String)> {
    let mut out = vec![];
    let mut skip = 0;
    for (i, c) in line.char_indices() {
        if i < skip
            || !matches!(c, 'h' | 'H')
            || !scheme(&line[i..])
            || line[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        {
            continue;
        }
        let (mut depth, mut brackets) = (0, 0);
        let mut end = i;
        for c in line[i..].chars() {
            match c {
                '(' => depth += 1,
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                '[' => brackets += 1,
                ']' if brackets == 0 => break,
                ']' => brackets -= 1,
                '<' | '>' | '"' | '\'' | '`' | '\\' | '│' | '。' | '，' | '）' => break,
                _ if c.is_control() || c.is_whitespace() => break,
                _ => (),
            }
            end += c.len_utf8();
        }
        skip = end;
        let s = line[i..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        if s.chars().count() <= 2048 && authority(s).is_some() {
            let mut normalized = s.to_owned();
            normalized[..s.find(':').unwrap()].make_ascii_lowercase();
            out.push((i..i + s.len(), normalized));
        }
    }
    out
}
pub fn forwarded_port(url: &str) -> Option<u16> {
    if !scheme(url) {
        return None;
    }
    let a = url.split_once("://")?.1.split(['/', '?', '#']).next()?;
    let (host, port) = a.rsplit_once(':')?;
    if !matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0") {
        return None;
    }
    port.parse().ok().filter(|n| *n != 0)
}
#[test]
fn boundaries() {
    let s = "https://example.com/".to_owned() + &"x".repeat(2028);
    assert_eq!(scan(&format!("{s}!! {s}x https://b;")).len(), 2);
    assert_eq!(
        scan("[https://[::1]:90/a_(b)](https://c/d#!z)")[0].1,
        "https://[::1]:90/a_(b)"
    );
    assert_eq!(forwarded_port("http://[::1]:42/a"), Some(42));
    assert!(scan("xhttp://a https://").is_empty())
}

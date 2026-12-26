#![deny(unsafe_code)]
//! Re-scan the accumulated prefix on stream updates and on completion.
fn remote(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    s.starts_with("https:") || s.starts_with("http:") || s.starts_with("mailto:")
}
fn basename(path: &str) -> String {
    let mut bytes = Vec::new();
    let mut src = path.as_bytes();
    while let Some((&c, tail)) = src.split_first() {
        if c == b'%'
            && let Some(n) = tail
                .get(..2)
                .and_then(|b| std::str::from_utf8(b).ok())
                .and_then(|s| u8::from_str_radix(s, 16).ok())
        {
            bytes.push(n);
            src = &tail[2..]
        } else {
            bytes.push(c);
            src = tail
        }
    }
    String::from_utf8_lossy(&bytes)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}
fn escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn tag(raw: &str) -> String {
    let inner = &raw[1..raw.len() - 1];
    let close = inner.starts_with('/');
    let name = inner
        .trim_start_matches('/')
        .split([' ', '\t', '/'])
        .next()
        .unwrap_or_default();
    let void = matches!(name, "br" | "hr" | "img" | "input");
    let attr = inner.trim_start_matches('/')[name.len()..].trim();
    let href = attr
        .strip_prefix("href=")
        .map(|v| v.trim_matches(['\'', '"']));
    if !(void
        || matches!(
            name,
            "p" | "a"
                | "div"
                | "span"
                | "table"
                | "thead"
                | "tbody"
                | "tr"
                | "td"
                | "th"
                | "strong"
                | "b"
                | "em"
                | "i"
                | "ul"
                | "li"
                | "ol"
                | "pre"
                | "code"
                | "details"
                | "summary"
                | "blockquote"
        ))
        || (!void
            && attr.ends_with('/')
            && !(attr == "/" && name == "td")
            && !href.is_some_and(remote))
    {
        return escaped(raw);
    }
    if close {
        return format!("</{name}>");
    }
    if name == "a"
        && let Some(url) = href
        && remote(url)
        && !url.contains(['\'', '"', '<', '>', ' ', '\t'])
    {
        return format!("<a href=\"{}\">", escaped(url));
    }
    if void || attr == "/" {
        format!("<{name}/>")
    } else {
        format!("<{name}>")
    }
}
fn prose(line: &str, base: usize, open: &mut Vec<usize>) -> String {
    let mut out = String::new();
    let mut labels = Vec::new();
    let mut s = line;
    while !s.is_empty() {
        if s.starts_with(":::visual") || s.starts_with(":::webhook") {
            break;
        }
        if s.starts_with('`') {
            let n = s.bytes().take_while(|b| *b == 96).count();
            let end = s[n..].find(&s[..n]).map_or(s.len(), |i| i + 2 * n);
            out.push_str(&s[..end]);
            s = &s[end..];
            continue;
        }
        if s.starts_with("<!--") {
            open.push(base + out.len());
            out.push_str("<!--");
            s = &s[4..];
            continue;
        }
        if s.starts_with("-->") {
            open.pop();
            out.push_str("-->");
            s = &s[3..];
            continue;
        }
        if s.starts_with('<') {
            if let Some(i) = s.find('>') {
                let raw = &s[..=i];
                if raw.starts_with("<file://") {
                    out.push_str(&escaped(&basename(&raw[1..i])))
                } else if remote(&raw[1..i]) {
                    out.push_str(&escaped(&raw[1..i]))
                } else {
                    out.push_str(&tag(raw))
                }
                s = &s[i + 1..];
                continue;
            }
            out.push_str("&lt;");
            s = &s[1..];
            continue;
        }
        if s.starts_with('[') {
            labels.push((out.len(), out.ends_with('!')))
        } else if s.starts_with("](")
            && let Some((at, image)) = labels.pop()
        {
            let mut depth = 1;
            let end = s[2..].char_indices().find_map(|(i, c)| {
                if c == '(' {
                    depth += 1
                } else if c == ')' {
                    depth -= 1
                }
                (depth == 0).then_some(i + 2)
            });
            let Some(i) = end else {
                out.push_str(&escaped(s));
                break;
            };
            let path = s[2..i].trim_matches(['<', '>']);
            if remote(path) {
                out.push_str(&escaped(&s[..=i]))
            } else {
                let label = out[at + 1..].to_string();
                out.truncate(at - usize::from(image));
                let start = open.partition_point(|&i| i < base + at);
                if label.is_empty() || label.contains(['/', '\\']) {
                    open.truncate(start);
                    out.push_str(&escaped(&basename(path)))
                } else {
                    for pos in &mut open[start..] {
                        *pos -= 1 + usize::from(image);
                    }
                    out.push_str(&label)
                }
            }
            s = &s[i + 1..];
            continue;
        }
        let c = s.chars().next().unwrap();
        out.push(c);
        s = &s[c.len_utf8()..]
    }
    out
}
pub fn render(text: &str) -> String {
    render_stream(text, text.len()).0
}
/// Byte cursor in the sanitized stream, before comment flood protection.
pub fn render_stream(text: &str, cursor: usize) -> (String, usize) {
    let mut open = Vec::new();
    let mut escape = Vec::new();
    let flush = |open: &mut Vec<usize>, escape: &mut Vec<usize>| {
        if open.len() > 64 {
            escape.append(open)
        } else {
            open.clear()
        }
    };

    let mut out = String::new();
    let mut fence = None;
    let mut boundary = true;
    let mut owned = false;
    let mut code = false;
    for line in text.split_inclusive('\n') {
        let body = line.trim_start_matches(' ');
        let indent = line.len() - body.len() >= 4 || body.starts_with('\t');
        let mark = body
            .chars()
            .next()
            .filter(|c| matches!(c, '`' | '~'))
            .map(|c| (c, body.chars().take_while(|v| *v == c).count()))
            .filter(|(_, n)| *n >= 3);
        if let Some((c, n)) = fence {
            if mark.is_some_and(|(m, k)| m == c && k >= n && body[k..].trim().is_empty()) {
                fence = None;
                boundary = true;
                owned = false
            }
            out.push_str(line);
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut open, &mut escape);
            boundary = true;
            out.push_str(line);
            continue;
        }
        if !indent {
            owned = body.starts_with("[^")
                || ["- ", "+ ", "* "].iter().any(|m| body.starts_with(m))
                || body
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .starts_with(". ");
            code = false;
            if mark.is_some() {
                flush(&mut open, &mut escape);
                fence = mark;
                out.push_str(line);
                continue;
            }
        } else if boundary && !owned {
            code = true
        }
        boundary = false;
        if code {
            out.push_str(line)
        } else {
            out.push_str(&prose(line.trim_end_matches('\n'), out.len(), &mut open));
            if line.ends_with('\n') {
                out.push('\n')
            }
        }
    }
    flush(&mut open, &mut escape);
    let cursor = cursor.min(out.len());
    let mut adjusted = cursor;
    if escape.is_empty() {
        return (out, cursor);
    }
    let mut guarded = String::with_capacity(out.len() + escape.len() * 3);
    let mut start = 0;
    for i in escape {
        guarded.push_str(&out[start..i]);
        guarded.push_str("&lt;");
        start = i + 1;
        if i < cursor {
            adjusted += 3;
        }
    }
    guarded.push_str(&out[start..]);
    (guarded, adjusted)
}
#[test]
fn block_flood_and_stream_cursor() {
    let small = "<!--".repeat(64);
    let large = "<!--".repeat(65);
    assert_eq!(render(&small), small);
    assert_eq!(render(&format!("{large}-->")), format!("{large}-->"));
    let input = format!("{small}\n\n{large}here\n~~~\n{large}\n~~~");
    let (out, c) = render_stream(&input, input.find("here").unwrap());
    assert!(out[c..].starts_with("here"));
    assert_eq!(out.matches("&lt;!--").count(), 65);
    assert_eq!(render_stream(&large, 4).1, 7);
    assert_eq!(render(&format!("[{large}/](local)")), "local");
    assert_eq!(render(&format!("[{large}](local)")), render(&large));
}
pub fn inline_math(text: &str) -> Option<&str> {
    math_nodes(text).next()
}
pub fn math_nodes(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        loop {
            let (_, rest) = text.split_once('$')?;
            let (body, tail) = rest.split_once('$')?;
            if let Some(node) = expression(body) {
                text = tail;
                return Some(node);
            }
            text = rest;
        }
    })
}
fn expression(body: &str) -> Option<&str> {
    if body.trim() != body
        || body.is_empty()
        || body.contains(['\n', '$'])
        || body.contains(".tsx")
        || body.contains(").")
        || body.ends_with('(')
        || body.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    if body.starts_with(|c: char| c.is_ascii_digit())
        && body
            .split_whitespace()
            .nth(1)
            .is_some_and(|s| s.starts_with(char::is_alphabetic))
    {
        return None;
    }
    let mut depth = 0;
    for c in body.chars() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0).then_some(body)
}

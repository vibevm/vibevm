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
fn prose(line: &str) -> String {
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
                if label.is_empty() || label.contains(['/', '\\']) {
                    out.push_str(&escaped(&basename(path)))
                } else {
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
/// All raw comment openers are escaped in prose (also below the flood threshold).
pub fn render(text: &str) -> String {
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
            out.push_str(&prose(line.trim_end_matches('\n')));
            if line.ends_with('\n') {
                out.push('\n')
            }
        }
    }
    out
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

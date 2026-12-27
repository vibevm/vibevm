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
    if name == "input" && attr.split_whitespace().any(|a| a == r#"type="checkbox""#) {
        return r#"<input type="checkbox" disabled />"#.into();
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
    let mut remove = Vec::new();
    let mut slash = 0;
    let mut no_end = false;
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
            if !no_end && let Some(i) = s.find('>') {
                let raw = &s[..=i];
                if raw.starts_with("<file://") {
                    out.push_str(&escaped(&basename(&raw[1..i])))
                } else if remote(&raw[1..i]) {
                    out.push_str(raw)
                } else {
                    out.push_str(&tag(raw))
                }
                s = &s[i + 1..];
                continue;
            }
            no_end = true;
            out.push_str("&lt;");
            s = &s[1..];
            continue;
        }
        if s.starts_with('[') {
            labels.push((
                out.len(),
                out.ends_with('!'),
                slash,
                open.len(),
                remove.len(),
            ))
        } else if s.starts_with("](")
            && let Some((at, image, before, opens, removed)) = labels.pop()
        {
            let end = if s.starts_with("](<") {
                s.find(">)").map(|i| i + 1)
            } else {
                super::carousel::paired(&s[2..], '(', ')').map(|i| i + 1)
            };
            let Some(i) = end else {
                out.push_str(&escaped(s));
                break;
            };
            let dest = s[2..i].trim();
            let path = dest
                .strip_prefix('<')
                .and_then(|v| v.split_once('>'))
                .map_or_else(
                    || dest.split_whitespace().next().unwrap_or_default(),
                    |(p, _)| p,
                );
            if remote(path)
                || (!image && path.contains('(') && !path.contains(['/', '\\', ':', '%']))
            {
                out.push_str(&s[..=i]);
                slash += 1
            } else if out.len() == at + 1 || slash != before {
                out.truncate(at - usize::from(image));
                open.truncate(opens);
                remove.truncate(removed);
                slash = before;
                out.push_str(&escaped(&basename(path)))
            } else {
                remove.push((at - usize::from(image), at + 1))
            }
            s = &s[i + 1..];
            continue;
        }
        let c = s.chars().next().unwrap();
        if matches!(c, '/' | '\\') || c.is_control() {
            slash += 1
        }
        out.push(c);
        s = &s[c.len_utf8()..]
    }
    if remove.is_empty() {
        return out;
    }
    let mut skip = vec![false; out.len()];
    for (a, b) in remove {
        skip[a..b].fill(true)
    }
    let mut positions = open.iter_mut().rev().take_while(|p| **p >= base).peekable();
    let mut deleted = skip.iter().filter(|v| **v).count();
    for i in (0..skip.len()).rev() {
        deleted -= usize::from(skip[i]);
        if positions.peek().is_some_and(|p| **p == base + i) {
            *positions.next().unwrap() -= deleted
        }
    }
    let mut i = 0;
    out.retain(|c| {
        let keep = !skip[i];
        i += c.len_utf8();
        keep
    });
    out
}
pub fn render(text: &str) -> String {
    render_stream(text, text.len()).0
}
/// Byte cursor before comment flood protection. End-of-stream tracks the end
/// even when escaping HTML or unwrapping links changes the prefix length.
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
    for line in super::blocks::lines(text) {
        let body = line.trim_start_matches(' ');
        let indent = line.len() - body.len() >= 4 || body.starts_with('\t');
        let mark = super::blocks::fence(line).map(|(m, n, _)| (m, n));
        if let Some((c, n)) = fence {
            if !indent && mark.is_some_and(|(m, k)| m == c && k >= n && body[k..].trim().is_empty())
            {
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
            owned = (body.starts_with("[^") && body.contains("]:"))
                || ["- ", "+ ", "* "].iter().any(|m| body.starts_with(m))
                || body
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .starts_with(['.', ')'])
                    && body.starts_with(|c: char| c.is_ascii_digit());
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
            let content = line.trim_end_matches(['\r', '\n']);
            out.push_str(&prose(content, out.len(), &mut open));
            out.push_str(&line[content.len()..]);
        }
    }
    flush(&mut open, &mut escape);
    let cursor = if cursor >= text.len() {
        out.len()
    } else {
        out.floor_char_boundary(cursor.min(out.len()))
    };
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

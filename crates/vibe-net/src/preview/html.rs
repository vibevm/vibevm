#![deny(unsafe_code)]
use std::{collections::BTreeMap, io::Read};
const MAX: usize = 1048576;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub title: String,
    pub description: String,
    pub site: String,
    pub url: String,
}
impl Metadata {
    pub(super) fn size(&self) -> usize {
        self.title.len() + self.description.len() + self.site.len() + self.url.len()
    }
}
fn charset(s: &str) -> Option<&str> {
    let (_, tail) = s.split_once("charset")?;
    let v = tail
        .trim_start()
        .strip_prefix('=')?
        .trim_start()
        .trim_start_matches(['\'', '"']);
    Some(v.split(['\'', '"', ' ', ';', '>', '/']).next()?)
}
fn decode(bytes: &[u8], mime: &str) -> String {
    let hint = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    let encoding = if bytes.starts_with(&[0xff, 0xfe]) {
        "utf-16le"
    } else if bytes.starts_with(&[0xfe, 0xff]) {
        "utf-16be"
    } else if let Some(b) = bytes.strip_prefix(&[239, 187, 191]) {
        return String::from_utf8_lossy(b).into_owned();
    } else {
        charset(mime)
            .or_else(|| {
                hint.split("<meta")
                    .skip(1)
                    .find_map(|s| charset(s.split('>').next()?))
            })
            .unwrap_or("utf-8")
    };
    match encoding {
        "utf-16" | "utf-16le" | "utf-16be" => String::from_utf16_lossy(
            &bytes
                .chunks_exact(2)
                .map(|b| {
                    if encoding == "utf-16be" {
                        u16::from_be_bytes([b[0], b[1]])
                    } else {
                        u16::from_le_bytes([b[0], b[1]])
                    }
                })
                .collect::<Vec<_>>(),
        )
        .trim_start_matches('\u{feff}')
        .to_owned(),
        "iso-8859-1" | "latin1" | "windows-1252" => bytes.iter().map(|b| char::from(*b)).collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}
fn clean(s: &str, max: usize) -> String {
    let mut text = String::new();
    let mut tail = s;
    while let Some((a, b)) = tail.split_once('&') {
        text.push_str(a);
        tail = b;
        let Some((key, rest)) = b.get(..b.len().min(16)).and_then(|v| v.split_once(';')) else {
            text.push('&');
            continue;
        };
        let c = match key {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => key
                .strip_prefix("#x")
                .or_else(|| key.strip_prefix("#X"))
                .and_then(|x| u32::from_str_radix(x, 16).ok())
                .or_else(|| key.strip_prefix('#')?.parse().ok())
                .and_then(char::from_u32),
        };
        if let Some(c) = c {
            text.push(c);
            tail = &b[key.len() + 1..]
        } else {
            text.push('&')
        }
        let _ = rest;
    }
    text.push_str(tail);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(max).collect();
    if text.chars().count() > max {
        out.pop();
        out.push('…')
    }
    out
}
fn attrs(mut s: &str) -> BTreeMap<String, &str> {
    let mut a = BTreeMap::new();
    while !s.is_empty() {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let n = s
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(s.len());
        let name = s[..n].to_ascii_lowercase();
        s = s[n..].trim_start();
        let Some(value) = s.strip_prefix('=') else {
            continue;
        };
        s = value.trim_start();
        let (v, rest) = if s.starts_with(['\'', '"']) {
            let q = s.chars().next().unwrap();
            s[1..].split_once(q).unwrap_or((&s[1..], ""))
        } else {
            s.split_once(char::is_whitespace).unwrap_or((s, ""))
        };
        a.entry(name).or_insert(v);
        s = rest;
    }
    a
}
fn parse(s: &str, url: &str) -> (bool, Option<Metadata>) {
    let lower = s.to_ascii_lowercase();
    let mut cursor = 0;
    let mut inert = Vec::new();
    let mut values = BTreeMap::new();
    let mut ended = false;
    while let Some(k) = lower[cursor..].find('<') {
        let i = cursor + k;
        let t = &lower[i + 1..];
        if t.starts_with("!--") {
            let Some(n) = t.find("-->") else { break };
            cursor = i + 1 + n + 3;
            continue;
        }
        let mut q = None;
        let Some(n) = t.find(|c| {
            if q == Some(c) {
                q = None
            } else if q.is_none() && matches!(c, '\'' | '"') {
                q = Some(c)
            }
            c == '>' && q.is_none()
        }) else {
            break;
        };
        cursor = i + n + 2;
        let tag = t[..n].trim();
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        if let Some(close) = name.strip_prefix('/') {
            if inert.last() == Some(&close) {
                inert.pop();
            } else if inert.is_empty() && close == "head" {
                ended = true;
                break;
            }
            continue;
        }
        if matches!(
            name,
            "script" | "style" | "textarea" | "title" | "noscript" | "iframe" | "xmp"
        ) {
            let close = format!("</{name}>");
            let Some(end) = lower[cursor..].find(&close) else {
                break;
            };
            if name == "title" && inert.is_empty() {
                values
                    .entry("title".to_owned())
                    .or_insert(&s[cursor..cursor + end]);
            }
            cursor += end + close.len();
            continue;
        }
        if matches!(name, "template" | "select" | "svg" | "math" | "object") {
            if !tag.ends_with('/') {
                inert.push(name)
            }
            continue;
        }
        if !inert.is_empty() {
            continue;
        }
        if name == "meta" {
            let a = attrs(&s[i + 1..i + n + 1]);
            if let (Some(k), Some(v)) = (
                a.get("property").or_else(|| a.get("name")),
                a.get("content"),
            ) {
                values.entry(k.to_ascii_lowercase()).or_insert(*v);
            }
        }
    }
    let pick = |keys: &[&str], max| {
        keys.iter()
            .filter_map(|k| values.get(*k))
            .map(|v| clean(v, max))
            .find(|x| !x.is_empty())
            .unwrap_or_default()
    };
    let title = pick(&["og:title", "twitter:title", "title"], 200);
    let description = pick(
        &["og:description", "twitter:description", "description"],
        400,
    );
    let site = pick(&["og:site_name"], 200);
    (
        ended,
        (!title.is_empty() || !description.is_empty()).then(|| Metadata {
            title,
            description,
            site,
            url: url.into(),
        }),
    )
}
pub fn read(mut reader: impl Read, mime: &str, url: &str) -> Option<Metadata> {
    let mime = mime.to_ascii_lowercase();
    if !matches!(
        mime.split(';').next()?.trim(),
        "text/html" | "application/xhtml+xml"
    ) {
        return None;
    }
    let mut data = vec![];
    let mut buf = [0; 16384];
    let mut last: usize = 0;
    loop {
        let cap = buf.len().min(MAX - data.len());
        let n = reader.read(&mut buf[..cap]).ok()?;
        data.extend_from_slice(&buf[..n]);
        let done = n == 0 || data.len() == MAX;
        let recent = &data[last.saturating_sub(20)..];
        last = data.len();
        if done
            || recent.windows(6).any(|w| w.eq_ignore_ascii_case(b"</head"))
            || recent.windows(12).any(|w| {
                w.eq_ignore_ascii_case(b"<\0/\0h\0e\0a\0d\0")
                    || w.eq_ignore_ascii_case(b"\0<\0/\0h\0e\0a\0d")
            })
        {
            let (stop, m) = parse(&decode(&data, &mime), url);
            if stop || done {
                return m;
            }
        }
    }
}
#[test]
fn active() {
    let s = "<!-- </head> --><script>\"</head>\"</script><template><title>bad</title></template><select></head></select><svg><title>bad</title></svg><meta name='description' content='A &#38; B'><title>fallback</title><meta property='og:title' content='Good &#x41;'></head><meta property='og:site_name' content='bad'>";
    let bytes = [255, 254]
        .into_iter()
        .chain(s.encode_utf16().flat_map(u16::to_le_bytes))
        .collect::<Vec<_>>();
    let m = read(bytes.as_slice(), "text/html; charset=utf-8", "url").unwrap();
    assert_eq!(m.title, "Good A");
    assert_eq!(m.description, "A & B");
    assert!(m.site.is_empty());
    assert!(read(&b"<title>x</title>"[..], "text/plain", "url").is_none())
}

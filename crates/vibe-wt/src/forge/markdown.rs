#![deny(unsafe_code)]
//! Render from text only. No raw HTML, active embeds or implicit network fetches.
use super::{Project, segment};
use url::Url;
pub fn safe_url(raw: &str) -> bool {
    !raw.contains(['\\', '"', '\'', '<', '>'])
        && !raw.chars().any(|c| c.is_control() || c.is_whitespace())
        && Url::parse(raw).is_ok_and(|u| {
            matches!(u.scheme(), "http" | "https")
                && u.host().is_some()
                && u.username().is_empty()
                && u.password().is_none()
        })
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn issue<'a>(s: &'a str, p: &Project) -> Option<(&'a str, String)> {
    let prefix = s
        .bytes()
        .take_while(|c| c.is_ascii_alphanumeric() || b"-_./".contains(c))
        .count();
    let rest = s[prefix..].strip_prefix('#')?;
    let len = rest.bytes().take_while(u8::is_ascii_digit).count();
    let num = rest[..len].parse::<u64>().ok()?;
    let tail = &rest[len..];
    if num == 0
        || tail.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '#')
        || tail.starts_with("..#")
        || tail
            .trim_start_matches(['.', '/'])
            .starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let repo = if prefix == 0 {
        p.slug()
    } else {
        let (a, b) = s[..prefix].split_once('/')?;
        if !segment(a) || !segment(b) {
            return None;
        }
        &s[..prefix]
    };
    Some((
        &s[..prefix + 1 + len],
        format!("https://{}/{repo}/issues/{num}", p.host()),
    ))
}
fn inline(line: &str, p: &Project) -> String {
    let mut out = String::new();
    let mut s = line;
    while !s.is_empty() {
        let prev = line[..line.len() - s.len()].chars().next_back();
        if let Some(after) = s.strip_prefix('`') {
            let n = 1 + after.bytes().take_while(|&b| b == b'`').count();
            let ticks = &s[..n];
            if let Some((code, tail)) = s[n..].split_once(ticks) {
                out += &format!("<code>{}</code>", escape(code));
                s = tail;
                continue;
            }
        }
        if (s.starts_with('[') || s.starts_with("!["))
            && let Some((label, after)) = s.split_once("](")
            && let Some((target, tail)) = after.split_once(')')
        {
            let label = if let Some(alt) = label.strip_prefix("![") {
                format!("[image: {}]", escape(alt))
            } else {
                escape(&label[1..])
            };
            if safe_url(target) {
                out += &format!("<a href=\"{}\">{label}</a>", escape(target))
            } else {
                out += &label
            }
            s = tail;
            continue;
        }
        if prev.is_none_or(|c| c.is_whitespace() || "({,;:".contains(c))
            && let Some((text, link)) = issue(s, p)
        {
            out += &format!("<a href=\"{}\">{}</a>", escape(&link), escape(text));
            s = &s[text.len()..];
            continue;
        }
        let c = s.chars().next().unwrap();
        out += &escape(&s[..c.len_utf8()]);
        s = &s[c.len_utf8()..];
    }
    out
}
#[derive(Default, Debug)]
pub struct Document {
    pub html: String,
    pub closed_fences: usize,
    pub open_fence: bool,
}
pub fn render(text: &str, p: &Project, streaming: bool) -> Document {
    let mut doc = Document::default();
    let mut fence = None;
    let mut aside = false;
    let mut quoted = false;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        if let Some((mark, n)) = fence {
            if indent <= 3
                && trimmed.trim_end().len() >= n
                && trimmed.trim_end().chars().all(|c| c == mark)
                && (!streaming || raw.ends_with('\n'))
            {
                doc.html += "</code></pre>";
                doc.closed_fences += 1;
                fence = None
            } else {
                doc.html += &escape(raw)
            }
            continue;
        }
        if !line.starts_with('>') {
            quoted = false;
            if aside {
                doc.html += "</aside>";
                aside = false
            }
        }
        if indent <= 3
            && let Some(c @ ('`' | '~')) = trimmed.chars().next()
        {
            let n = trimmed.chars().take_while(|&v| v == c).count();
            if n >= 3 && (c != '`' || !trimmed[n..].contains('`')) {
                fence = Some((c, n));
                doc.html += "<pre><code>";
                continue;
            }
        }
        if let Some(body) = line.strip_prefix('>') {
            let body = body.trim();
            if !quoted && body.starts_with("<!--") && body.ends_with("-->") {
                continue;
            }
            if !quoted
                && let Some(title) = ["Note", "Tip", "Important", "Warning", "Caution"]
                    .into_iter()
                    .find(|t| body.trim_end_matches('\\') == format!("[!{}]", t.to_uppercase()))
            {
                doc.html += &format!("<aside><strong>{title}</strong>");
                aside = true;
                quoted = true;
                continue;
            }
            quoted = true;
            if aside {
                doc.html += &inline(body, p);
                doc.html.push('\n');
                continue;
            }
        }
        doc.html += &inline(line, p);
        doc.html.push('\n');
    }
    if aside {
        doc.html += "</aside>"
    }
    if fence.is_some() {
        doc.open_fence = true;
        doc.html += "</code></pre>"
    }
    doc
}

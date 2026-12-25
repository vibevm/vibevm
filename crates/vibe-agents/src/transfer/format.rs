#![deny(unsafe_code)]
use vibe_mux::clipboard::TextAdmission;
pub(super) fn bounded(s: String) -> Option<String> {
    TextAdmission::default().write(&s).ok()?;
    Some(s)
}
pub(super) fn fence(text: &str, lang: &str) -> String {
    let tag = match lang {
        "typescript" => "ts",
        "javascript" => "js",
        "plaintext" => "",
        "markdown" => "md",
        s if s.contains(['`', '\n', '\r']) => "",
        s => s,
    };
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let ticks = "`".repeat(3.max(longest + 1));
    format!("{ticks}{tag}\n{text}\n{ticks}")
}
pub(super) fn quote(text: &str) -> String {
    text.split('\n')
        .map(|l| {
            if l.is_empty() {
                ">".into()
            } else {
                format!("> {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
pub struct Selection<'a> {
    pub start: u32,
    pub column: u32,
    pub end: u32,
    pub end_column: u32,
    pub text: &'a str,
}
impl Selection<'_> {
    fn inclusive(&self) -> Option<(u32, &str)> {
        if self.start == 0 || self.end < self.start || self.text.is_empty() {
            return None;
        }
        if self.end_column == 1 && self.end > self.start {
            Some((
                self.end - 1,
                self.text
                    .strip_suffix("\r\n")
                    .or_else(|| self.text.strip_suffix(['\n', '\r']))
                    .unwrap_or(self.text),
            ))
        } else {
            Some((self.end, self.text))
        }
    }
}
pub fn contextual(path: &str, lang: &str, s: &Selection<'_>) -> Option<String> {
    if s.start == s.end {
        return None;
    }
    let (end, text) = s.inclusive()?;
    if text.is_empty() {
        return None;
    }
    let range = if end == s.start {
        format!("Line: {end}")
    } else {
        format!("Lines: {}-{end}", s.start)
    };
    bounded(format!("File: {path}\n{range}\n\n{}", fence(text, lang)))
}
pub fn editor_quote(path: &str, lang: &str, mut selections: Vec<Selection<'_>>) -> Option<String> {
    selections.sort_by_key(|s| (s.start, s.column));
    let blocks = selections
        .iter()
        .filter_map(|s| {
            let (end, text) = s.inclusive()?;
            Some(format!("{path}:{}-{end}\n{}", s.start, fence(text, lang)))
        })
        .collect::<Vec<_>>();
    if blocks.is_empty() {
        return None;
    }
    bounded(quote(&blocks.join("\n\n")))
}
pub fn terminal_quote(title: &str, selection: &str) -> Option<String> {
    let s = selection.trim_end();
    if s.is_empty() {
        return None;
    }
    let margin = s
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()?;
    let body = s
        .lines()
        .map(|l| l.get(margin..).unwrap_or("").trim_end())
        .collect::<Vec<_>>()
        .join("\n");
    bounded(quote(&format!("{title}\n{}", fence(&body, ""))))
}
pub fn gutter(path: &str, line: u32) -> String {
    format!("{path}:{line}")
}
pub fn forge_url(
    file_url: Option<&str>,
    line: u32,
    selection: Option<(u32, u32)>,
) -> Option<String> {
    let base = file_url?.split('#').next()?.trim();
    if base.is_empty() {
        return None;
    }
    let anchor = match selection {
        Some((a, b)) if a < b && (a..=b).contains(&line) => format!("L{a}-L{b}"),
        _ => format!("L{line}"),
    };
    Some(format!("{base}#{anchor}"))
}
pub fn preview_code(raw: &str, windows: bool) -> Option<String> {
    let raw = raw.replace("\r\n", "\n").replace('\r', "\n");
    bounded(
        if windows && raw.encode_utf16().take(262145).count() <= 262144 {
            raw.replace('\n', "\r\n")
        } else {
            raw
        },
    )
}
pub fn preview_quote(
    path: &str,
    source: &str,
    lines: Option<(usize, usize)>,
    selected: &str,
) -> Option<String> {
    if selected.trim().is_empty() {
        return None;
    }
    let block = if let Some((a, b)) = lines {
        if a == 0 || a > b {
            return None;
        }
        let text = source.lines().collect::<Vec<_>>().get(a - 1..b)?.join("\n");
        let range = if a == b {
            a.to_string()
        } else {
            format!("{a}-{b}")
        };
        format!("{path}:{range}\n{}", fence(&text, "md"))
    } else {
        format!("{path}\n{}", fence(selected, ""))
    };
    bounded(quote(&block))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reply<'a> {
    pub agent: Option<&'a str>,
    pub excerpt: String,
}
impl<'a> Reply<'a> {
    pub fn parse(text: &'a str) -> Option<(Self, &'a str)> {
        let (header, rest) = text.split_once('\n')?;
        let agent = if header == "> Replying to my earlier message:" {
            None
        } else {
            Some(
                header
                    .strip_prefix("> Replying to the earlier message from ")?
                    .strip_suffix(':')?,
            )
        };
        let (body, words) = rest.split_once("\n\n")?;
        let excerpt = body
            .split('\n')
            .map(|l| {
                l.strip_prefix("> ")
                    .or_else(|| l.strip_prefix('>').filter(|r| r.is_empty()))
            })
            .collect::<Option<Vec<_>>>()?
            .join("\n");
        Some((Self { agent, excerpt }, words))
    }
    pub fn extract(agent: Option<&'a str>, message: &str) -> Self {
        let mut body = Self::own_words(message);
        if body.chars().count() > 500 {
            body = body.chars().take(499).chain(['…']).collect()
        }
        Self {
            agent,
            excerpt: body,
        }
    }
    fn own_words(message: &str) -> String {
        let mut text = message;
        while let Some((_, rest)) = Reply::parse(text) {
            text = rest
        }
        let mut code = None;
        let mut lines = Vec::new();
        for line in text.lines() {
            let t = line.trim_start();
            if let Some((mark, n)) = code {
                if t.starts_with(mark)
                    && t.trim_end().len() >= n
                    && t.trim_end_matches(' ').chars().all(|c| c == mark)
                {
                    code = None;
                    continue;
                }
                lines.push(line);
                continue;
            }
            if t.starts_with("```") || t.starts_with("~~~") {
                let mark = t.chars().next().unwrap();
                code = Some((mark, t.chars().take_while(|c| *c == mark).count()));
                continue;
            }
            let mut s = t;
            loop {
                let token = s.split_whitespace().next().unwrap_or("");
                if token.is_empty() {
                    break;
                }
                if matches!(token, ">" | "-" | "*" | "+")
                    || token.chars().all(|c| c == '#')
                    || token
                        .strip_suffix(['.', ')'])
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
                {
                    s = s[token.len()..].trim_start()
                } else {
                    break;
                }
            }
            lines.push(s)
        }
        lines.join("\n")
    }
    /// None leaves the chip intact for a subsequent message.
    pub fn prepend(&self, words: &str, known_command: bool, images: bool) -> Option<String> {
        if known_command || (!images && words.trim_start().starts_with('/')) {
            return None;
        }
        let author = self.agent.map_or_else(
            || "my earlier message".into(),
            |s| format!("the earlier message from {s}"),
        );
        Some(format!(
            "> Replying to {author}:\n{}\n\n{words}",
            quote(&self.excerpt)
        ))
    }
}
/// `ordinal` is the resolved list start/value; None denotes an unordered item.
pub struct ListItem<'a> {
    pub indent: usize,
    pub ordinal: Option<u32>,
    pub text: &'a str,
}
pub fn transcript(draft: &str, items: &[ListItem<'_>]) -> Option<String> {
    let mut lines = vec![];
    for item in items {
        let marker = if items.len() == 1 {
            String::new()
        } else {
            format!(
                "{}{}",
                " ".repeat(item.indent),
                item.ordinal
                    .map_or_else(|| "- ".into(), |n| format!("{n}. "))
            )
        };
        let normalized = item
            .text
            .replace("\r\n", "\n")
            .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
        for (i, line) in normalized.split('\n').enumerate() {
            lines.push(if i == 0 {
                format!("{marker}{line}")
            } else if line.is_empty() {
                String::new()
            } else {
                format!("{}{line}", " ".repeat(marker.len()))
            })
        }
    }
    if items.iter().all(|i| i.text.is_empty()) {
        return None;
    }
    let sep = if draft.is_empty() || draft.ends_with("\n\n") {
        ""
    } else if draft.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    bounded(format!("{draft}{sep}{}\n\n", quote(&lines.join("\n"))))
}
#[test]
fn editor() {
    let mut s = Selection {
        start: 2,
        column: 1,
        end: 3,
        end_column: 1,
        text: "```\r\n",
    };
    assert_eq!(
        contextual("a", "typescript", &s).unwrap(),
        "File: a\nLine: 2\n\n````ts\n```\n````"
    );
    s.end = 2;
    assert!(contextual("a", "", &s).is_none());
    assert_eq!(gutter("C:\\x", 5), "C:\\x:5");
    assert_eq!(
        forge_url(Some("url"), 3, Some((1, 5))).unwrap(),
        "url#L1-L5"
    );
    assert!(forge_url(None, 1, None).is_none());
    assert_eq!(preview_code("a\r\nb\rc", false).unwrap(), "a\nb\nc");
    assert_eq!(preview_code("a\r\nb\n", true).unwrap(), "a\r\nb\r\n");
    assert_eq!(
        preview_quote("f", "a\nb", Some((2, 2)), "b").unwrap(),
        "> f:2\n> ```md\n> b\n> ```"
    );
}
#[test]
fn replies() {
    let r = Reply::extract(Some("A"), "# hi\n```\n  a\n```");
    assert_eq!(r.excerpt, "hi\n  a");
    assert!(r.prepend("/test", false, false).is_none());
    let s = r.prepend("- words\n", false, false).unwrap();
    assert_eq!(Reply::parse(&s), Some((r, "- words\n")));
    assert_eq!(Reply::extract(None, &s).excerpt, "words");
    let e = Reply::extract(None, &"😀".repeat(501)).excerpt;
    assert_eq!(e.chars().count(), 500);
    assert!(e.ends_with('…'));
}
#[test]
fn lists() {
    let items = [
        ListItem {
            indent: 0,
            ordinal: Some(3),
            text: "x\r\ny",
        },
        ListItem {
            indent: 3,
            ordinal: None,
            text: "z",
        },
    ];
    assert_eq!(
        transcript("a", &items).unwrap(),
        "a\n\n> 3. x\n>    y\n>    - z\n\n"
    );
    assert_eq!(transcript("", &items[..1]).unwrap(), "> x\n> y\n\n");
}

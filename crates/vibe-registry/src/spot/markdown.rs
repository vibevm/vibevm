//! Markdown captions for Telegram. All entity coordinates refer to the rendered UTF-16 text.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use super::transport::TelegramError;
use serde::{Deserialize, Serialize};

mod diagnostics;
pub use diagnostics::{TelegramIssue, TelegramIssueKind, TelegramReport, telegram_diagnostics};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramEntity {
    pub offset: u32,
    pub length: u32,
    pub kind: TelegramEntityKind,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramEntityKind {
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Spoiler,
    Code,
    Pre { language: Option<String> },
    TextUrl { url: String },
    Blockquote,
    ExpandableBlockquote,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormattedTelegramText {
    pub text: String,
    pub entities: Vec<TelegramEntity>,
}
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}
pub fn validate_caption(text: &str) -> Result<(), TelegramError> {
    if utf16_len(text) > 1024 {
        Err(TelegramError::Internal(
            "Telegram caption exceeds 1024 UTF-16 code units".into(),
        ))
    } else {
        Ok(())
    }
}
#[derive(Default)]
struct Builder {
    out: FormattedTelegramText,
    units: usize,
}
impl Builder {
    fn push(&mut self, s: &str) {
        self.out.text.push_str(s);
        self.units += utf16_len(s)
    }
    fn span(&mut self, start: usize, kind: TelegramEntityKind) {
        if self.units > start
            && let (Ok(offset), Ok(length)) = (start.try_into(), (self.units - start).try_into())
        {
            self.out.entities.push(TelegramEntity {
                offset,
                length,
                kind,
            })
        }
    }
    fn inline(&mut self, s: &str, depth: usize) {
        if depth >= 32 {
            self.push(s);
            return;
        }
        let mut i = 0;
        while let Some(c) = s[i..].chars().next() {
            let old = i;
            let r = &s[i..];
            if c == '\\'
                && let Some(next) = r[1..].chars().next().filter(|c| "*_~`\\[]|".contains(*c))
            {
                self.push(&r[1..1 + next.len_utf8()]);
                i += 1 + next.len_utf8();
                continue;
            }
            if c == '['
                && let Some(close) = r[1..].find([']', '[']).map(|j| j + 1)
                && r[close..].starts_with("](")
                && let Some(end) = r[close + 2..].find(')').map(|j| j + close + 2)
            {
                let url = &r[close + 2..end];
                if safe_url(url) {
                    let start = self.units;
                    self.inline(&r[1..close], depth + 1);
                    self.span(start, TelegramEntityKind::TextUrl { url: url.into() });
                } else {
                    self.push(&r[..=end])
                }
                i += end + 1;
                continue;
            }
            let m = ["**", "__", "~~", "||", "`", "*", "_"]
                .into_iter()
                .find(|m| r.starts_with(m));
            if let Some(m) = m {
                if m != "_"
                    || !s[..i]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
                {
                    let mut j = m.len();
                    while let Some(k) = r[j..].find(m) {
                        let end = j + k;
                        j = end + m.len();
                        if end == m.len()
                            || r[..end].bytes().rev().take_while(|b| *b == b'\\').count() % 2 != 0
                            || (m == "_"
                                && r[j..].chars().next().is_some_and(char::is_alphanumeric))
                        {
                            continue;
                        }
                        let start = self.units;
                        let inner = &r[m.len()..end];
                        if m == "`" {
                            self.push(inner)
                        } else {
                            self.inline(inner, depth + 1)
                        }
                        use TelegramEntityKind as K;
                        self.span(
                            start,
                            match m {
                                "**" => K::Bold,
                                "__" => K::Underline,
                                "~~" => K::Strikethrough,
                                "||" => K::Spoiler,
                                "`" => K::Code,
                                _ => K::Italic,
                            },
                        );
                        i += j;
                        break;
                    }
                }
                if i != old {
                    continue;
                }
                self.push(m);
                i += m.len();
            } else {
                self.push(&r[..c.len_utf8()]);
                i += c.len_utf8();
            }
        }
    }
}
pub(super) fn safe_url(url: &str) -> bool {
    ["https://", "http://", "tg://"].iter().any(|p| {
        url.strip_prefix(p)
            .is_some_and(|r| !r.is_empty() && !r.starts_with('/'))
    }) && !url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
}
fn quote_prefix(line: &str) -> Option<(&str, TelegramEntityKind)> {
    for prefix in [">! ", "**> "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some((rest, TelegramEntityKind::ExpandableBlockquote));
        }
    }
    line.strip_prefix("> ")
        .map(|rest| (rest, TelegramEntityKind::Blockquote))
}

fn list_prefix(line: &str) -> Option<(&'static str, &str)> {
    for (prefix, marker) in [
        ("- [x] ", "☑ "),
        ("- [X] ", "☑ "),
        ("- [ ] ", "☐ "),
        ("- ", "• "),
        ("* ", "• "),
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some((marker, rest));
        }
    }
    None
}

pub(super) fn fence_open(line: &str) -> Option<(char, usize, &str)> {
    let body = line.trim_start_matches(' ');
    if line.len() - body.len() > 3 {
        return None;
    }
    let marker @ ('`' | '~') = body.chars().next()? else {
        return None;
    };
    let info = body.trim_start_matches(marker);
    let len = body.len() - info.len();
    if len < 3 || (marker == '`' && info.contains('`')) {
        return None;
    }
    Some((marker, len, info))
}

pub(super) fn is_fence_close(line: &str, marker: char, min_len: usize) -> bool {
    fence_open(line).is_some_and(|(found, len, rest)| {
        found == marker && len >= min_len && rest.trim_ascii().is_empty()
    })
}

pub fn markdown_to_telegram(input: &str) -> FormattedTelegramText {
    let normalized = input.replace("\r\n", "\n");
    let lines: Vec<_> = normalized.split_inclusive('\n').collect();
    let mut b = Builder::default();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let body = line.trim_end_matches('\n');
        if let Some((marker, len, lang)) = fence_open(body) {
            if let Some(end) = lines[i + 1..]
                .iter()
                .position(|l| is_fence_close(l, marker, len))
                .map(|j| i + j + 1)
            {
                let start = b.units;
                for (j, l) in lines[i + 1..end].iter().enumerate() {
                    b.push(if i + 2 + j == end {
                        l.trim_end_matches('\n')
                    } else {
                        l
                    })
                }
                b.span(
                    start,
                    TelegramEntityKind::Pre {
                        language: (!lang.trim().is_empty()).then(|| lang.trim().into()),
                    },
                );
                if lines[end].ends_with('\n') {
                    b.push("\n")
                }
                i = end + 1;
                continue;
            } else {
                for l in &lines[i..] {
                    b.push(l)
                }
                break;
            }
        }
        if let Some((_, kind)) = quote_prefix(body) {
            let start = b.units;
            while i < lines.len() {
                let Some((rest, next_kind)) = quote_prefix(lines[i]) else {
                    break;
                };
                if next_kind != kind {
                    break;
                }
                b.inline(rest.trim_end_matches('\n'), 0);
                i += 1;
                if i < lines.len() && quote_prefix(lines[i]).is_some_and(|(_, next)| next == kind) {
                    b.push("\n")
                }
            }
            b.span(start, kind);
            if lines[i - 1].ends_with('\n') {
                b.push("\n")
            }
            continue;
        }
        let hashes = body.bytes().take_while(|c| *c == b'#').count();
        if (1..=6).contains(&hashes) && body[hashes..].starts_with(' ') {
            let start = b.units;
            b.inline(&body[hashes + 1..], 0);
            b.span(start, TelegramEntityKind::Bold)
        } else if let Some((marker, rest)) = list_prefix(body) {
            b.push(marker);
            b.inline(rest, 0)
        } else {
            b.inline(body, 0)
        }
        if line.ends_with('\n') {
            b.push("\n")
        }
        i += 1
    }
    b.out
        .entities
        .sort_by_key(|e| (e.offset, std::cmp::Reverse(e.length)));
    b.out
}

#[cfg(test)]
#[path = "markdown/w2_tg_fence_tests.rs"]
mod w2_tg_fence_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use TelegramEntityKind as K;
    #[test]
    fn spans() {
        let f = markdown_to_telegram("🚀 **привет _мир_** __x__ ~~y~~ ||s|| *z* foo_bar_baz");
        assert_eq!(f.text, "🚀 привет мир x y s z foo_bar_baz");
        assert_eq!(
            f.entities
                .iter()
                .map(|e| (e.offset, e.length, &e.kind))
                .collect::<Vec<_>>(),
            [
                (3, 10, &K::Bold),
                (10, 3, &K::Italic),
                (14, 1, &K::Underline),
                (16, 1, &K::Strikethrough),
                (18, 1, &K::Spoiler),
                (20, 1, &K::Italic)
            ]
        );
    }
    #[test]
    fn blocks() {
        let f = markdown_to_telegram("# Title\n> **one**\n> two\n```rust\n*x*\n```\n");
        assert_eq!(f.text, "Title\none\ntwo\n*x*\n");
        assert!(
            f.entities
                .iter()
                .any(|e| e.kind == K::Blockquote && e.length == 7)
        );
        assert!(
            f.entities
                .iter()
                .any(|e| matches!(&e.kind,K::Pre{language:Some(l)} if l=="rust"))
        );
    }
    #[test]
    fn links_and_literals() {
        let f = markdown_to_telegram(
            r"\*x\* `**literal**` [*go*](https://example.org) [no](javascript:test) **open",
        );
        assert_eq!(f.text, "*x* **literal** go [no](javascript:test) **open");
        assert_eq!(f.entities.len(), 3);
        assert!(
            f.entities
                .iter()
                .any(|e| matches!(e.kind, K::TextUrl { .. }))
        );
        assert!(validate_caption(&"🔥".repeat(512)).is_ok());
        assert!(validate_caption(&"🔥".repeat(513)).is_err());
    }
}

#[cfg(test)]
mod extended_tests {
    use super::*;
    use TelegramEntityKind as K;

    #[test]
    fn expandable_quotes_group_and_keep_utf16_offsets() {
        let rendered = markdown_to_telegram("🚀\n>! **one**\n**> two\n> plain\n>! 🚀");
        assert_eq!(rendered.text, "🚀\none\ntwo\nplain\n🚀");
        assert!(rendered.entities.contains(&TelegramEntity {
            offset: 3,
            length: 7,
            kind: K::ExpandableBlockquote,
        }));
        assert!(rendered.entities.contains(&TelegramEntity {
            offset: 11,
            length: 5,
            kind: K::Blockquote,
        }));
        assert!(rendered.entities.contains(&TelegramEntity {
            offset: 17,
            length: 2,
            kind: K::ExpandableBlockquote,
        }));
        assert!(validate_caption(&rendered.text).is_ok());
    }

    #[test]
    fn task_and_bullet_lists_preserve_inline_entities_and_fences() {
        let rendered = markdown_to_telegram(
            "- [x] **done**\n- [X] 🚀\n- [ ] todo\n- item\n* item\n```\n- [x] raw\n* raw\n```",
        );
        assert_eq!(
            rendered.text,
            "☑ done\n☑ 🚀\n☐ todo\n• item\n• item\n- [x] raw\n* raw"
        );
        assert!(rendered.entities.contains(&TelegramEntity {
            offset: 2,
            length: 4,
            kind: K::Bold,
        }));
        assert_eq!(markdown_to_telegram(r"\- literal").text, r"\- literal");
        assert_eq!(markdown_to_telegram("before - item").text, "before - item");
    }

    #[test]
    fn quote_serialization_remains_backwards_compatible() {
        assert_eq!(
            serde_json::to_string(&K::Blockquote).unwrap(),
            r#""blockquote""#
        );
        assert_eq!(
            serde_json::from_str::<K>(r#""blockquote""#).unwrap(),
            K::Blockquote
        );
        assert_eq!(
            serde_json::to_string(&K::ExpandableBlockquote).unwrap(),
            r#""expandable_blockquote""#
        );
    }
}

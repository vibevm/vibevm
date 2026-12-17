//! Pure, source-line diagnostics for the Telegram caption subset.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use super::{fence_open, is_fence_close, markdown_to_telegram, safe_url, utf16_len};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramReport {
    pub rendered_utf16: usize,
    pub limit_utf16: usize,
    pub issues: Vec<TelegramIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramIssue {
    /// One-based source line. Document-wide caption overflow is attached to line 1.
    pub line: usize,
    pub kind: TelegramIssueKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelegramIssueKind {
    InlineImage,
    Table,
    HorizontalRule,
    HtmlTag,
    HeadingFlattened,
    UnsafeUrl,
    CaptionTooLong,
}

/// Inspect without I/O or mutation. Length is measured from the actual rendered
/// caption, not its Markdown source. Each issue kind occurs at most once per line.
pub fn telegram_diagnostics(input: &str) -> TelegramReport {
    let rendered_utf16 = utf16_len(&markdown_to_telegram(input).text);
    let normalized = input.replace("\r\n", "\n");
    let lines: Vec<_> = normalized.split('\n').collect();
    let mut issues = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some((marker, len, _)) = fence_open(line) {
            // Mirror the converter: an unclosed fence is preserved literally.
            if let Some(end) = lines[i + 1..]
                .iter()
                .position(|line| is_fence_close(line, marker, len))
            {
                i += end + 2;
                continue;
            }
            break;
        }
        inspect_line(line, i + 1, &mut issues);
        i += 1;
    }
    if rendered_utf16 > 1024 {
        issues.push(TelegramIssue {
            line: 1,
            kind: TelegramIssueKind::CaptionTooLong,
        });
    }
    TelegramReport {
        rendered_utf16,
        limit_utf16: 1024,
        issues,
    }
}

fn issue(issues: &mut Vec<TelegramIssue>, line: usize, kind: TelegramIssueKind) {
    if !issues
        .iter()
        .rev()
        .take_while(|i| i.line == line)
        .any(|i| i.kind == kind)
    {
        issues.push(TelegramIssue { line, kind });
    }
}

fn inspect_line(line: &str, number: usize, issues: &mut Vec<TelegramIssue>) {
    use TelegramIssueKind as K;
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        issue(issues, number, K::HeadingFlattened);
    }
    let mut visible = String::new();
    let mut i = 0;
    while let Some(c) = line[i..].chars().next() {
        let rest = &line[i..];
        if c == '\\'
            && let Some(next) = rest[1..].chars().next()
        {
            visible.push(' ');
            i += 1 + next.len_utf8();
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            visible.push(' ');
            i += end + 2;
            continue;
        }
        let image = rest.starts_with("![");
        let link = if image { &rest[1..] } else { rest };
        if link.starts_with('[')
            && let Some(close) = link[1..].find([']', '[']).map(|j| j + 1)
            && link[close..].starts_with("](")
            && let Some(end) = link[close + 2..].find(')').map(|j| j + close + 2)
        {
            if image {
                issue(issues, number, K::InlineImage);
            }
            // Local image paths are unsupported images, not unsafe hyperlinks.
            if !safe_url(&link[close + 2..end]) && (!image || link[close + 2..end].contains(':')) {
                issue(issues, number, K::UnsafeUrl);
            }
            visible.push(' ');
            i += end + 1 + usize::from(image);
            continue;
        }
        if c == '<'
            && let Some(end) = rest.find('>')
        {
            let inner = &rest[1..end];
            if inner.contains("://")
                || inner.starts_with("javascript:")
                || inner.starts_with("data:")
            {
                if !safe_url(inner) {
                    issue(issues, number, K::UnsafeUrl);
                }
            } else if html_tag(inner) {
                issue(issues, number, K::HtmlTag);
            }
            visible.push(' ');
            i += end + 1;
            continue;
        }
        visible.push(c);
        i += c.len_utf8();
    }
    let trimmed = visible.trim();
    // Spoiler delimiters are Telegram-native, not table columns.
    let without_spoilers = trimmed.replace("||", "");
    if without_spoilers.contains('|')
        && ((without_spoilers.starts_with('|') && without_spoilers.ends_with('|'))
            || without_spoilers
                .split('|')
                .filter(|cell| !cell.trim().is_empty())
                .count()
                >= 2)
    {
        issue(issues, number, K::Table);
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() >= 3
        && b"-*_"
            .iter()
            .any(|marker| compact.bytes().all(|b| b == *marker))
    {
        issue(issues, number, K::HorizontalRule);
    }
}

fn html_tag(inner: &str) -> bool {
    let tag = inner.strip_prefix('/').unwrap_or(inner);
    let name = tag.split([' ', '\t', '/']).next().unwrap_or_default();
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use TelegramIssueKind as K;

    #[test]
    fn rendered_length_is_exact_and_limit_is_inclusive() {
        let input = format!("# **{}**", "🚀".repeat(512));
        let report = telegram_diagnostics(&input);
        assert_eq!((report.rendered_utf16, report.limit_utf16), (1024, 1024));
        assert!(!report.issues.iter().any(|i| i.kind == K::CaptionTooLong));
        let report = telegram_diagnostics(&(input + "a"));
        assert_eq!(report.rendered_utf16, 1025);
        assert!(report.issues.contains(&TelegramIssue {
            line: 1,
            kind: K::CaptionTooLong
        }));
    }

    #[test]
    fn unsupported_constructs_have_one_based_source_lines() {
        let report = telegram_diagnostics(
            "# Title\r\n![cover](./cover.png)\r\n| a | b |\r\n---\r\n<b>Hi</b>\r\n[x](javascript:alert)",
        );
        for (line, kind) in [
            (1, K::HeadingFlattened),
            (2, K::InlineImage),
            (3, K::Table),
            (4, K::HorizontalRule),
            (5, K::HtmlTag),
            (6, K::UnsafeUrl),
        ] {
            assert!(report.issues.contains(&TelegramIssue { line, kind }));
        }
        assert_eq!(report.issues.len(), 6);
    }

    #[test]
    fn code_and_escaped_syntax_do_not_warn() {
        let input = "```md\n# title\n![x](bad)\n| a | b |\n```\n`<b>` `![x](bad)`\n\\# literal\n\\![x](https://example.org)\n||secret||";
        assert!(telegram_diagnostics(input).issues.is_empty());
        assert!(telegram_diagnostics("```\n# literal").issues.is_empty());
    }

    #[test]
    fn rendered_length_handles_lists_quotes_links_and_crlf() {
        let input = ">! **🚀**\r\n- [x] [go](https://example.org)\r\n";
        let report = telegram_diagnostics(input);
        assert_eq!(report.rendered_utf16, utf16_len("🚀\n☑ go\n"));
        assert!(report.issues.is_empty());
        assert_eq!(telegram_diagnostics("").rendered_utf16, 0);
    }

    #[test]
    fn detects_unsafe_image_urls_but_not_local_image_paths() {
        let report = telegram_diagnostics(
            "![x](javascript:bad)\n![local](./image.png)\n<ftp://example.org>\n<https://example.org>",
        );
        assert!(report.issues.contains(&TelegramIssue {
            line: 1,
            kind: K::UnsafeUrl
        }));
        assert!(!report.issues.contains(&TelegramIssue {
            line: 2,
            kind: K::UnsafeUrl
        }));
        assert!(report.issues.contains(&TelegramIssue {
            line: 3,
            kind: K::UnsafeUrl
        }));
        assert!(!report.issues.iter().any(|i| i.line == 4));
    }
}

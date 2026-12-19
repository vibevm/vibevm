#![deny(unsafe_code)]
//! One visual row at a time; byte offsets always refer to the unchanged source.
use super::contribution::WrapPolicy;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(crate) const SOFT_HYPHEN: char = '\u{ad}';
pub(crate) fn is_no_break(ch: char) -> bool {
    matches!(
        ch,
        '\u{a0}' | '\u{202f}' | '\u{2007}' | '\u{2011}' | '\u{2060}' | '\u{feff}'
    )
}
pub(crate) fn is_break_space(ch: char) -> bool {
    ch.is_whitespace() && !is_no_break(ch)
}
fn forbidden(a: char, b: char) -> bool {
    is_no_break(a) || is_no_break(b) || "«([„“".contains(a) || "—»)],.;:!?…".contains(b)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowBreak {
    /// Includes hanging spaces and discretionary hyphens.
    pub end: usize,
    pub cells: usize,
    pub indent: usize,
    pub hyphen: bool,
}
/// Choose the last fitting boundary of the highest available priority. If even
/// one protected cluster cannot fit, consume it whole rather than split or loop.
pub(crate) fn next_row(
    text: &str,
    width: usize,
    policy: WrapPolicy,
    continuation: bool,
) -> RowBreak {
    let indent = match policy {
        WrapPolicy::Code {
            continuation_indent,
        } if continuation => usize::from(continuation_indent).min(width.saturating_sub(1)),
        _ => 0,
    };
    let limit = width.max(1);
    let mut cells = indent;
    let mut candidates = [None; 4];
    let mut previous = None;
    let mut graphemes = text.grapheme_indices(true).peekable();
    while let Some((i, g)) = graphemes.next() {
        let ch = g.chars().next().unwrap();
        let end = i + g.len();
        let next = graphemes.peek().and_then(|(_, g)| g.chars().next());
        let shy = ch == SOFT_HYPHEN;
        let advance = if shy {
            0
        } else if ch == '\t' {
            4 - cells % 4
        } else {
            g.width()
        };
        let hanging = ch == ' ' && cells == limit;
        if cells + advance > limit
            && !hanging
            && let Some(best) = candidates.iter().flatten().next()
        {
            return *best;
        }
        if !hanging {
            cells += advance;
        }
        let row = RowBreak {
            end,
            cells,
            indent,
            hyphen: false,
        };
        let Some(after) = next else {
            return row;
        };
        let scheme = ch == '/' && (text[..end].ends_with(":/") || text[..end].ends_with("://"));
        let letters = previous.is_some_and(char::is_alphabetic) && after.is_alphabetic();
        if !forbidden(ch, after) && !scheme && after != SOFT_HYPHEN && after != ' ' {
            let priority = if is_break_space(ch) || ("-–".contains(ch) && letters) {
                0
            } else if shy {
                1
            } else if "/.?&".contains(ch)
                || (ch == '-'
                    && previous.is_some_and(char::is_alphanumeric)
                    && after.is_alphanumeric())
            {
                2
            } else {
                3
            };
            if !shy || cells < limit {
                let point = RowBreak {
                    hyphen: shy,
                    cells: cells + usize::from(shy),
                    ..row
                };
                if cells > limit {
                    return point;
                }
                candidates[priority] = Some(point);
            }
        }
        previous = Some(ch);
    }
    RowBreak {
        end: text.len(),
        cells,
        indent,
        hyphen: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(mut s: &str, width: usize) -> Vec<&str> {
        let mut out = Vec::new();
        while !s.is_empty() {
            let r = next_row(s, width, WrapPolicy::Prose, false);
            assert!(r.end > 0);
            out.push(&s[..r.end]);
            s = &s[r.end..];
        }
        out
    }
    #[test]
    fn prose() {
        assert_eq!(
            rows("До дома 10\u{a0}км пешком", 8),
            ["До дома ", "10\u{a0}км ", "пешком"]
        );
        assert_eq!(rows("слово — слово", 7), ["слово — ", "слово"]);
        assert_eq!(
            rows("Вот «цитата» здесь.", 9),
            ["Вот ", "«цитата» ", "здесь."]
        );
        assert_eq!(rows("северо-запад", 7), ["северо-", "запад"]);
        assert_eq!(
            rows("Здесь живёт кошка.", 6),
            ["Здесь ", "живёт ", "кошка."]
        );
        for glue in [
            '\u{a0}', '\u{202f}', '\u{2007}', '\u{2011}', '\u{2060}', '\u{feff}',
        ] {
            let s = format!("a{glue}b");
            assert_eq!(rows(&s, 1), [s.as_str()]);
        }
    }
    #[test]
    fn discretionary_and_url() {
        let s = "элек\u{ad}трификация";
        let r = next_row(s, 10, WrapPolicy::Prose, false);
        assert_eq!((&s[..r.end], r.cells, r.hyphen), ("элек\u{ad}", 5, true));
        assert_eq!(next_row(s, 20, WrapPolicy::Prose, false).cells, 14);
        let url = "https://example.org/a/b/c?x=1&y=2";
        assert_eq!(rows(url, 16), ["https://example.", "org/a/b/c?x=1&", "y=2"]);
    }
    #[test]
    fn cluster_and_indent() {
        assert_eq!(rows("a\u{301}б", 1), ["a\u{301}", "б"]);
        let r = next_row(
            "abcdef",
            5,
            WrapPolicy::Code {
                continuation_indent: 2,
            },
            true,
        );
        assert_eq!((r.end, r.indent), (3, 2));
    }
}

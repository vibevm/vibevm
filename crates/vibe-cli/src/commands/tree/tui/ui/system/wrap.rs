#![deny(unsafe_code)]
use super::{Tier, UnicodeWidthStr};
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;

/// Convert before measuring, never after hit boxes have been computed.
pub(super) fn display(text: &str, tier: Tier) -> Cow<'_, str> {
    if tier != Tier::T0 || text.is_ascii() {
        return Cow::Borrowed(text);
    }
    const RU: [&str; 32] = [
        "a", "b", "v", "g", "d", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s",
        "t", "u", "f", "kh", "ts", "ch", "sh", "shch", "\"", "y", "'", "e", "yu", "ya",
    ];
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
            continue;
        }
        let s = match c.to_lowercase().next().unwrap_or(c) {
            'ё' => "yo",
            ch @ 'а'..='я' => RU[ch as usize - 'а' as usize],
            '…' => "...",
            '←' => "<-",
            '→' => "->",
            '↑' => "Up",
            '↓' => "Down",
            '·' => "|",
            '—' | '–' => "-",
            '✓' => "+",
            '⚠' => "!",
            '✕' => "x",
            _ => "?",
        };
        let start = out.len();
        out.push_str(s);
        if c.is_uppercase() {
            out[start..start + 1].make_ascii_uppercase();
        }
    }
    Cow::Owned(out)
}

pub(crate) fn wrap_text(text: &str, width: usize) -> Vec<String> {
    text.split('\n')
        .flat_map(|line| {
            let trimmed = line.trim_start_matches(' ');
            let indent = line.len() - trimmed.len();
            wrap_indented(&line[..indent], indent, trimmed, width)
        })
        .collect()
}
pub(crate) fn wrap_indented(
    first_prefix: &str,
    cont_indent: usize,
    text: &str,
    width: usize,
) -> Vec<String> {
    if width == 0 {
        return vec![];
    }
    let indent = " ".repeat(cont_indent.min(width - 1));
    let mut rows = Vec::new();
    let mut line = if first_prefix.trim().is_empty() {
        " ".repeat(first_prefix.width().min(width - 1))
    } else {
        first_prefix.to_owned()
    };
    let mut used = line.width();
    let mut has_word = false;
    for (i, para) in text.split('\n').enumerate() {
        if i > 0 {
            rows.push(line);
            line = indent.clone();
            used = line.len();
            has_word = false;
        }
        for word in para.split_whitespace() {
            let len = word.width();
            if used + usize::from(has_word) + len > width && (has_word || used > indent.len()) {
                rows.push(line);
                line = indent.clone();
                used = line.len();
                has_word = false;
            }
            if has_word {
                line.push(' ');
                used += 1;
            }
            for g in word.graphemes(true) {
                let n = g.width();
                if used + n > width && used > indent.len() {
                    rows.push(line);
                    line = indent.clone();
                    used = line.len();
                }
                if used + n > width && line.trim().is_empty() {
                    line.clear();
                    used = 0;
                }
                line.push_str(g);
                used += n;
            }
            has_word = true;
        }
    }
    rows.push(line);
    rows
}
fn truncate(text: &str, width: usize, tier: Tier, head: bool) -> String {
    let text = display(text, tier);
    if text.width() <= width {
        return text.into_owned();
    }
    let mark = if tier == Tier::T0 {
        &"..."[..width.min(3)]
    } else if width == 0 {
        ""
    } else {
        "…"
    };
    let mut left = width - mark.width();
    let mut it = text.graphemes(true);
    let mut bytes = 0;
    while let Some(g) = if head { it.next_back() } else { it.next() } {
        if g.width() > left {
            break;
        }
        left -= g.width();
        bytes += g.len();
    }
    if head {
        format!("{mark}{}", &text[text.len() - bytes..])
    } else {
        format!("{}{mark}", &text[..bytes])
    }
}
pub(crate) fn truncate_tail(text: &str, width: usize, tier: Tier) -> String {
    truncate(text, width, tier, false)
}
pub(crate) fn truncate_head(path: &str, width: usize, tier: Tier) -> String {
    truncate(path, width, tier, true)
}

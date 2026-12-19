//! Line-local Markdown spans. All positions below count Unicode scalar values.
#![deny(unsafe_code)]

use super::fence_index::{FenceStateIndex, next_fence};
use crate::commands::tree::tui::{
    theme::Theme,
    ui::editor::{DecorationKind, DecorationProvider, DecorationSpan},
};
use ratatui_core::style::{Modifier, Style};
use ropey::Rope;
use smallvec::SmallVec;
use std::{borrow::Cow, ops::Range};
use unicode_width::UnicodeWidthStr;

type Spans = SmallVec<[DecorationSpan; 8]>;

pub(super) struct MarkdownDecorationProvider {
    fences: FenceStateIndex,
}

impl MarkdownDecorationProvider {
    // Both modes share the inline grammar; Telegram suppresses image rows separately.
    pub(super) fn new(fences: FenceStateIndex, _telegram_mode: bool) -> Self {
        Self { fences }
    }
}

fn emit(
    out: &mut Spans,
    char_range: Range<usize>,
    kind: DecorationKind,
    reveal_range: Range<usize>,
) {
    out.push(DecorationSpan {
        char_range,
        kind,
        reveal_range: Some(reveal_range),
        priority: 10,
        action: None,
        diagnostic: None,
    });
}

fn replace(text: &str, style: Style) -> DecorationKind {
    DecorationKind::Replace {
        text: text.to_owned(),
        style,
    }
}

impl DecorationProvider for MarkdownDecorationProvider {
    fn decorate_line(&self, rope: &Rope, line: usize, theme: &Theme, out: &mut Spans) {
        let Some(slice) = rope.get_line(line) else {
            return;
        };
        let text = Cow::from(slice);
        let text = text.trim_end_matches(['\r', '\n']);
        let len = text.chars().count();
        let ascii = theme.tier().uses_ascii_frames();
        let state = self.fences.fence_before(line);
        let after = next_fence(state, text);
        if state != after {
            let edge = if ascii {
                "+---+".to_owned()
            } else if let Some((marker, _)) = after {
                let info = text.trim_start().trim_start_matches(marker).trim();
                match info.split_whitespace().next() {
                    Some(lang) => format!("╭─ {lang} ─╮"),
                    None => "╭───╮".to_owned(),
                }
            } else {
                "╰───╯".to_owned()
            };
            emit(out, 0..len, replace(&edge, theme.code()), 0..len);
        } else if state.is_some() {
            emit(out, 0..len, DecorationKind::Style(theme.code()), 0..len);
        } else if is_rule(text) {
            let rule = if ascii { "-" } else { "─" };
            emit(out, 0..len, replace(&rule.repeat(len), theme.dim()), 0..len);
        } else {
            let start = prefix(text, len, theme, out);
            inline(&text.chars().collect::<Vec<_>>(), start, theme, out);
        }
    }
}

fn is_rule(text: &str) -> bool {
    let mut chars = text.chars().filter(|ch| !ch.is_whitespace());
    let Some(marker @ ('-' | '*' | '_')) = chars.next() else {
        return false;
    };
    chars.next() == Some(marker) && chars.next() == Some(marker) && chars.all(|ch| ch == marker)
}

fn prefix(text: &str, len: usize, theme: &Theme, out: &mut Spans) -> usize {
    let rest = text.trim_start_matches(' ');
    let start = text.len() - rest.len(); // ASCII spaces only
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        let end = start + hashes + 1;
        emit(out, start..end, DecorationKind::Conceal, start..end);
        emit(
            out,
            end..len,
            DecorationKind::Style(theme.text().add_modifier(Modifier::BOLD)),
            start..end,
        );
        return end;
    }
    for (marker, unicode, ascii) in [
        ("- [x] ", "☑ ", "[x] "),
        ("- [X] ", "☑ ", "[x] "),
        ("- [ ] ", "☐ ", "[ ] "),
        (">! ", "▸▎ ", ">> "),
        ("**> ", "▸▎ ", ">> "),
        ("> ", "▎ ", "> "),
        ("- ", "• ", "- "),
        ("* ", "• ", "- "),
        ("+ ", "• ", "- "),
    ] {
        if rest.starts_with(marker) {
            let end = start + marker.chars().count();
            let glyph = if theme.tier().uses_ascii_frames() {
                ascii
            } else {
                unicode
            };
            emit(
                out,
                start..end,
                replace(glyph, theme.ref_badge()),
                start..end,
            );
            return end;
        }
    }
    start
}

fn link(chars: &[char], start: usize) -> Option<(usize, usize)> {
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '[' => return None,
            ']' => break,
            _ => i += 1,
        }
    }
    if chars.get(i + 1) != Some(&'(') {
        return None;
    }
    let label_end = i;
    let mut depth = 1;
    i += 2;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '(' => depth += 1,
            ')' if depth == 1 => return Some((label_end, i + 1)),
            ')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

fn inline(chars: &[char], mut at: usize, theme: &Theme, out: &mut Spans) {
    let ascii = theme.tier().uses_ascii_frames();
    while at < chars.len() {
        let marker = chars[at];
        if marker == '\\' && chars.get(at + 1).is_some_and(char::is_ascii_punctuation) {
            emit(out, at..at + 1, DecorationKind::Conceal, at..at + 2);
            at += 2;
            continue;
        }
        if marker == '['
            && let Some((label, end)) = link(chars, at)
        {
            let style = theme.ref_badge().add_modifier(Modifier::UNDERLINED);
            emit(out, at..at + 1, DecorationKind::Conceal, at..end);
            emit(out, at + 1..label, DecorationKind::Style(style), at..end);
            emit(
                out,
                label..end,
                replace(if ascii { " ->" } else { " ↗" }, style),
                at..end,
            );
            at = end;
            continue;
        }
        let double = chars.get(at + 1) == Some(&marker);
        let n = match marker {
            '`' => chars[at..].iter().take_while(|&&ch| ch == marker).count(),
            '*' | '_' => {
                if double {
                    2
                } else {
                    1
                }
            }
            '~' | '|' if double => 2,
            _ => {
                at += 1;
                continue;
            }
        };
        let body = at + n;
        let mut close = body;
        while close < chars.len() {
            if chars[close] == '\\' && marker != '`' {
                close += 2;
            } else if chars[close] == marker {
                let run = chars[close..]
                    .iter()
                    .take_while(|&&ch| ch == marker)
                    .count();
                if run == n || (marker != '`' && run > n) {
                    break;
                }
                close += run;
            } else {
                close += 1;
            }
        }
        if close == body || close >= chars.len() {
            at = body;
            continue;
        }
        let end = close + n;
        let kind = match (marker, n) {
            ('|', _) => {
                let width = chars[body..close].iter().collect::<String>().width();
                let mask = if ascii { "#" } else { "▒" };
                replace(&mask.repeat(width), theme.dim())
            }
            ('`', _) => DecorationKind::Style(theme.code()),
            _ => {
                let modifier = match (marker, n) {
                    ('*', 2) => Modifier::BOLD,
                    ('_', 2) => Modifier::UNDERLINED,
                    ('~', _) => Modifier::CROSSED_OUT,
                    _ => Modifier::ITALIC,
                };
                DecorationKind::Style(Style::default().add_modifier(modifier))
            }
        };
        emit(out, at..body, DecorationKind::Conceal, at..end);
        emit(out, body..close, kind, at..end);
        emit(out, close..end, DecorationKind::Conceal, at..end);
        at = end;
    }
}

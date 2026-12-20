#![deny(unsafe_code)]
//! Lossless source-character to display-cell projection for individual Markdown tokens.
use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::system::style::SystemStyle;
use ratatui_core::{
    style::{Modifier, Style},
    text::Span,
};

pub(in super::super) struct Projection {
    pub spans: Vec<Span<'static>>,
    pub map: Vec<usize>,
    cells: usize,
    pub origins: Vec<(usize, bool)>,
}

impl Projection {
    pub fn new(source: &str) -> Self {
        Self {
            spans: Vec::new(),
            map: vec![0; source.chars().count() + 1],
            cells: 0,
            origins: Vec::new(),
        }
    }

    pub fn literal(&mut self, source: &str, start: usize, end: usize, style: Style) {
        let text = &source[start..end];
        let base = source[..start].chars().count();
        let mut index = base;
        for g in Span::raw(text).styled_graphemes(Style::default()) {
            for _ in g.symbol.chars() {
                self.map[index] = self.cells;
                index += 1;
            }
            self.cells += Span::raw(g.symbol).width();
        }
        self.map[index] = self.cells;
        self.origins.push((base, true));
        self.spans.push(Span::styled(text.to_owned(), style));
    }

    pub fn replace(&mut self, source: &str, start: usize, end: usize, text: &str, style: Style) {
        let first = source[..start].chars().count();
        let last = first + source[start..end].chars().count();
        self.map[first..last].fill(self.cells);
        self.cells += Span::raw(text).width();
        self.map[last] = self.cells;
        self.origins.push((first, false));
        self.spans.push(Span::styled(text.to_owned(), style));
    }
}

fn touched(cursor: Option<usize>, start: usize, end: usize, len: usize) -> bool {
    cursor.is_some_and(|at| at >= start && (at < end || (at == end && end == len)))
}

/// `cursor` is a UTF-8 byte boundary, never a screen-cell or character offset.
pub(in super::super) fn project(
    source: &str,
    cursor: Option<usize>,
    raw: bool,
    theme: &Theme,
) -> Projection {
    let mut out = Projection::new(source);
    let trimmed = source.trim_start_matches(' ');
    let indent = source.len() - trimmed.len();
    out.literal(source, 0, indent, theme.text());
    let hashes = trimmed.bytes().take_while(|c| *c == b'#').count();
    let mut style = theme.text();
    let ascii = theme.tier().uses_ascii_frames();
    let prefix = if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        style = match hashes {
            1 | 2 => SystemStyle(theme)
                .heading()
                .add_modifier(Modifier::BOLD)
                .remove_modifier(Modifier::UNDERLINED),
            3 => theme
                .text()
                .fg(theme.editor_text_fg())
                .add_modifier(Modifier::BOLD)
                .remove_modifier(Modifier::UNDERLINED),
            4 => SystemStyle(theme)
                .subtle()
                .add_modifier(Modifier::DIM | Modifier::BOLD),
            _ => SystemStyle(theme)
                .subtle()
                .add_modifier(Modifier::DIM)
                .remove_modifier(Modifier::BOLD),
        };
        Some((hashes + 1, ""))
    } else if trimmed.starts_with("- [x] ") || trimmed.starts_with("- [X] ") {
        Some((6, if ascii { "[x] " } else { "✓ " }))
    } else if trimmed.starts_with("- [ ] ") {
        Some((6, if ascii { "[ ] " } else { "☐ " }))
    } else if trimmed.starts_with(">! ") {
        style = theme
            .text()
            .fg(theme.color(crate::commands::tree::tui::theme::Role::Subtext));
        Some((3, if ascii { ">> " } else { "▸▎ " }))
    } else if trimmed.starts_with("**> ") {
        style = theme
            .text()
            .fg(theme.color(crate::commands::tree::tui::theme::Role::Subtext));
        Some((4, if ascii { ">> " } else { "▸▎ " }))
    } else if trimmed.starts_with("> ") {
        style = theme
            .text()
            .fg(theme.color(crate::commands::tree::tui::theme::Role::Subtext));
        Some((2, if ascii { "> " } else { "▎ " }))
    } else if ["- ", "* ", "+ "].iter().any(|p| trimmed.starts_with(p)) {
        Some((2, if ascii { "- " } else { "• " }))
    } else {
        None
    };
    let mut start = indent;
    if let Some((length, replacement)) = prefix {
        let end = indent + length;
        if raw || touched(cursor, indent, end, source.len()) {
            out.literal(source, indent, end, theme.ref_badge());
        } else {
            out.replace(source, indent, end, replacement, theme.ref_badge());
        }
        start = end;
    }
    inline(
        &mut out,
        source,
        start,
        source.len(),
        style,
        cursor,
        raw,
        theme,
        0,
    );
    out
}

pub(in super::super) fn inline_pair(rest: &str) -> Option<(&str, usize)> {
    let delimiter = if rest.starts_with('`') {
        let n = rest.bytes().take_while(|c| *c == b'`').count();
        &rest[..n]
    } else {
        ["**", "__", "~~", "||", "*", "_"]
            .into_iter()
            .find(|d| rest.starts_with(d))
            .unwrap_or("")
    };
    if !delimiter.is_empty()
        && let Some(n) = rest[delimiter.len()..].find(delimiter).filter(|n| *n > 0)
    {
        Some((delimiter, n))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn inline(
    out: &mut Projection,
    source: &str,
    mut at: usize,
    end: usize,
    style: Style,
    cursor: Option<usize>,
    raw: bool,
    theme: &Theme,
    depth: usize,
) {
    if depth >= 16 {
        out.literal(source, at, end, style);
        return;
    }
    while at < end {
        let rest = &source[at..end];
        if rest.starts_with('\\')
            && let Some(ch) = rest[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            let stop = at + 1 + ch.len_utf8();
            if raw || touched(cursor, at, stop, source.len()) {
                out.literal(source, at, stop, style);
            } else {
                out.replace(source, at, at + 1, "", theme.dim());
                out.literal(source, at + 1, stop, style);
            }
            at = stop;
            continue;
        }
        if rest.starts_with('[')
            && let Some((label, close)) = link_ends(rest)
        {
            let stop = at + close + 1;
            let expanded = raw || touched(cursor, at, stop, source.len());
            let link_style = style
                .patch(theme.ref_badge())
                .add_modifier(Modifier::UNDERLINED);
            if expanded {
                out.literal(source, at, at + 1, theme.dim());
                out.literal(source, at + 1, at + label, link_style);
                out.literal(source, at + label, stop, theme.dim());
            } else {
                out.replace(source, at, at + 1, "", theme.dim());
                inline(
                    out,
                    source,
                    at + 1,
                    at + label,
                    link_style,
                    None,
                    false,
                    theme,
                    depth + 1,
                );
                out.replace(
                    source,
                    at + label,
                    stop,
                    if theme.tier().uses_ascii_frames() {
                        " ->"
                    } else {
                        ""
                    },
                    link_style,
                );
            }
            at = stop;
            continue;
        }
        if let Some((delimiter, n)) = inline_pair(rest) {
            let inside = at + delimiter.len();
            let close = inside + n;
            let stop = close + delimiter.len();
            let expanded = raw || touched(cursor, at, stop, source.len());
            let token_style = match delimiter {
                "**" => style.add_modifier(Modifier::BOLD),
                "__" => style.add_modifier(Modifier::UNDERLINED),
                "~~" => style.add_modifier(Modifier::CROSSED_OUT),
                "||" => style.patch(theme.dim()),
                "*" | "_" => style.add_modifier(Modifier::ITALIC),
                _ => style.patch(theme.code()),
            };
            if expanded {
                out.literal(source, at, inside, theme.dim());
            } else {
                out.replace(source, at, inside, "", theme.dim());
            }
            if delimiter == "||" && !expanded {
                let mask = (if theme.tier().uses_ascii_frames() {
                    "#"
                } else {
                    "▒"
                })
                .repeat(Span::raw(&source[inside..close]).width());
                out.replace(source, inside, close, &mask, token_style);
            } else if delimiter.starts_with('`') || expanded {
                out.literal(source, inside, close, token_style);
            } else {
                inline(
                    out,
                    source,
                    inside,
                    close,
                    token_style,
                    None,
                    false,
                    theme,
                    depth + 1,
                );
            }
            if expanded {
                out.literal(source, close, stop, theme.dim());
            } else {
                out.replace(source, close, stop, "", theme.dim());
            }
            at = stop;
            continue;
        }
        let first = rest.chars().next().map_or(0, char::len_utf8);
        let length = rest[first..]
            .char_indices()
            .find(|(_, ch)| matches!(ch, '\\' | '[' | '`' | '*' | '_' | '~' | '|'))
            .map_or(rest.len(), |(n, _)| first + n);
        out.literal(source, at, at + length, style);
        at += length;
    }
}

pub(in super::super) fn link_ends(text: &str) -> Option<(usize, usize)> {
    let label = text.find("](")?;
    let mut depth = 1usize;
    for (offset, ch) in text[label + 2..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((label, label + 2 + offset));
                }
            }
            _ => {}
        }
    }
    None
}

pub(in super::super) fn byte_at(text: &str, character: usize) -> usize {
    text.char_indices()
        .nth(character)
        .map_or(text.len(), |(byte, _)| byte)
}

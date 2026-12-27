#![deny(unsafe_code)]
//! Shared Markdown presentation and lossless editor syntax highlighting.
//!
//! This deliberately supports the composer's Markdown subset, not HTML or a
//! complete CommonMark document model. Source highlighting never changes text.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");

use ratatui_core::style::{Modifier, Style};
use ratatui_core::text::{Line, Span};

use super::super::theme::Theme;

/// Render a read-only Markdown document at a terminal-cell width.
///
/// Width zero has no drawable rows. At positive widths every returned row fits
/// the supplied width, including code borders and wide Unicode graphemes.
#[must_use]
pub fn render_markdown(text: &str, width: u16, theme: &Theme) -> Vec<Line<'static>> {
    render_safe(&md::render(text), width, theme)
}
use super::super::theme::{Rgb, Role, project_color};
use vibe_agents::chat::markdown as md;
pub(crate) fn render_safe(text: &str, width: u16, theme: &Theme) -> Vec<Line<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let width = usize::from(width);
    let mut result = Vec::new();
    for block in md::blocks(text, false) {
        match block {
            md::Block::Blank => result.push(Line::default()),
            md::Block::Code { language, body } => {
                if let Some(slides) = md::carousel(language, body) {
                    for line in md::slide_lines(&slides) {
                        result.extend(wrap(vec![Span::styled(line, theme.code())], width))
                    }
                    continue;
                }
                code_edge(&mut result, width, true, theme);
                for line in body.split('\n') {
                    let line = line.trim_end_matches('\r');
                    let spans = md::highlight(language, line).map_or_else(
                        || vec![Span::styled(line.to_owned(), theme.code())],
                        |tokens| {
                            tokens
                                .iter()
                                .map(|token| {
                                    let rgb = if theme.is_light() {
                                        token.light
                                    } else {
                                        token.dark
                                    };
                                    Span::styled(
                                        token.text.clone(),
                                        theme.code().fg(project_color(
                                            Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
                                            Role::Foam,
                                            theme.tier(),
                                            theme.is_light(),
                                        )),
                                    )
                                })
                                .collect()
                        },
                    );
                    code_rows(&mut result, spans, width, theme)
                }
                code_edge(&mut result, width, false, theme);
            }
            md::Block::Paragraph(nodes) => paragraph(nodes, width, theme, &mut result),
            md::Block::Callout(name, nodes) => {
                result.push(Line::styled(
                    format!("▎ {name}"),
                    theme.ref_badge().add_modifier(Modifier::BOLD),
                ));
                if !nodes.is_empty() {
                    paragraph(nodes, width, theme, &mut result)
                }
            }
        }
    }
    if text.is_empty() || text.ends_with(['\n', '\r']) {
        result.push(Line::default())
    }
    result
}
fn paragraph(
    nodes: Vec<md::Node<'_>>,
    width: usize,
    theme: &Theme,
    result: &mut Vec<Line<'static>>,
) {
    for row in nodes.split(|n| matches!(n, md::Node::Break(_))) {
        let mut spans = Vec::new();
        let mut base = theme.text();
        for (i, node) in row.iter().enumerate() {
            let md::Node::Text(mut text, f) = *node else {
                continue;
            };
            if i == 0 && !f.code && !f.math && !f.link {
                let (prefix, body, style) = block(text, false, theme);
                spans = prefix;
                text = body;
                base = style
            }
            let mut style = base;
            if f.italic {
                style = style.add_modifier(Modifier::ITALIC)
            }
            if f.bold {
                style = style.add_modifier(Modifier::BOLD)
            }
            if f.strike {
                style = style.add_modifier(Modifier::CROSSED_OUT)
            }
            if f.link {
                style = style.add_modifier(Modifier::UNDERLINED)
            }
            if f.math || f.code {
                push(&mut spans, text, style.patch(theme.code()))
            } else if f.link {
                push(&mut spans, text, style)
            } else {
                spans.extend(inline(text, style, false, theme, 0))
            }
        }
        result.extend(wrap(spans, width))
    }
}

#[must_use]
pub(crate) fn highlight_source(line: &str, in_fence: bool, theme: &Theme) -> Line<'static> {
    if in_fence || fence_marker(line).is_some() {
        return Line::from(Span::styled(line.to_owned(), theme.code()));
    }
    let (mut spans, body, style) = block(line, true, theme);
    spans.extend(inline(body, style, true, theme, 0));
    Line::from(spans)
}

pub(super) fn next_fence(state: Option<(char, usize)>, line: &str) -> Option<(char, usize)> {
    match state {
        Some((m, n)) if closes_fence(line, m, n) => None,
        Some(_) => state,
        None => fence_marker(line),
    }
}

fn fence_marker(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|c| *c == marker).count();
    if count < 3 || (marker == '`' && trimmed[count..].contains('`')) {
        return None;
    }
    Some((marker, count))
}

fn closes_fence(line: &str, marker: char, count: usize) -> bool {
    let Some((candidate, length)) = fence_marker(line) else {
        return false;
    };
    candidate == marker && length >= count && line.trim_start()[length..].trim().is_empty()
}

fn block<'a>(line: &'a str, source: bool, theme: &Theme) -> (Vec<Span<'static>>, &'a str, Style) {
    let body = line.trim_start_matches(' ');
    let indent = line.len() - body.len();
    let mut spans = Vec::new();
    if indent > 0 {
        spans.push(Span::raw(line[..indent].to_owned()));
    }
    let hashes = body.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && (body.len() == hashes || body[hashes..].starts_with(' ')) {
        let end = hashes + usize::from(body[hashes..].starts_with(' '));
        if source {
            spans.push(Span::styled(body[..end].to_owned(), theme.ref_badge()));
        }
        return (
            spans,
            &body[end..],
            super::system::style::SystemStyle(theme).heading(),
        );
    }
    if body == ">" || body.starts_with("> ") {
        let end = if body == ">" { 1 } else { 2 };
        spans.push(Span::styled(
            if source { &body[..end] } else { "▎ " }.to_owned(),
            theme.ref_badge(),
        ));
        return (spans, &body[end..], theme.dim());
    }
    let marker_len = if body.starts_with("- ") || body.starts_with("* ") || body.starts_with("+ ") {
        Some(2)
    } else {
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0 && (body[digits..].starts_with(". ") || body[digits..].starts_with(") ")))
            .then_some(digits + 2)
    };
    if let Some(end) = marker_len {
        let marker = if source || end != 2 {
            &body[..end]
        } else {
            "• "
        };
        spans.push(Span::styled(marker.to_owned(), theme.ref_badge()));
        return (spans, &body[end..], theme.text());
    }
    (spans, body, theme.text())
}

fn push(spans: &mut Vec<Span<'static>>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut().filter(|last| last.style == style) {
        last.content.to_mut().push_str(text);
    } else {
        spans.push(Span::styled(text.to_owned(), style));
    }
}

fn inline(
    mut text: &str,
    style: Style,
    source: bool,
    theme: &Theme,
    depth: usize,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    // Bound recursive nesting for untrusted or accidentally pathological input.
    if depth >= 16 {
        push(&mut spans, text, style);
        return spans;
    }
    while !text.is_empty() {
        if let Some(rest) = text.strip_prefix('\\')
            && let Some(ch) = rest.chars().next().filter(char::is_ascii_punctuation)
        {
            let end = 1 + ch.len_utf8();
            push(
                &mut spans,
                if source { &text[..end] } else { &text[1..end] },
                style,
            );
            text = &text[end..];
            continue;
        }
        if text.starts_with('[')
            && let Some((label_end, url_end)) = link_ends(text)
        {
            if source {
                push(&mut spans, "[", theme.dim());
            }
            push(
                &mut spans,
                &text[1..label_end],
                style.patch(theme.code()).add_modifier(Modifier::UNDERLINED),
            );
            push(&mut spans, if source { "](" } else { " (" }, theme.dim());
            push(&mut spans, &text[label_end + 2..url_end], theme.dim());
            push(&mut spans, ")", theme.dim());
            text = &text[url_end + 1..];
            continue;
        }
        let delimiter = if text.starts_with('`') {
            let count = text.bytes().take_while(|b| *b == b'`').count();
            &text[..count]
        } else if text.starts_with("**") {
            "**"
        } else if text.starts_with("__") {
            "__"
        } else if text.starts_with('*') {
            "*"
        } else {
            ""
        };
        if !delimiter.is_empty()
            && let Some(relative) = text[delimiter.len()..].find(delimiter).filter(|n| *n > 0)
        {
            let end = delimiter.len() + relative;
            let code = delimiter.starts_with('`');
            let inner_style = if code {
                style.patch(theme.code())
            } else {
                style.add_modifier(if delimiter.len() == 2 {
                    Modifier::BOLD
                } else {
                    Modifier::ITALIC
                })
            };
            if source {
                push(&mut spans, delimiter, theme.dim());
            }
            if code {
                push(&mut spans, &text[delimiter.len()..end], inner_style);
            } else {
                spans.extend(inline(
                    &text[delimiter.len()..end],
                    inner_style,
                    source,
                    theme,
                    depth + 1,
                ));
            }
            if source {
                push(&mut spans, delimiter, theme.dim());
            }
            text = &text[end + delimiter.len()..];
            continue;
        }
        // Consume a whole UTF-8 scalar; never use character offsets as bytes.
        let end = text.chars().next().map_or(0, char::len_utf8);
        push(&mut spans, &text[..end], style);
        text = &text[end..];
    }
    spans
}

fn link_ends(text: &str) -> Option<(usize, usize)> {
    let label_end = text.find("](")?;
    let mut nesting = 1usize;
    for (offset, ch) in text[label_end + 2..].char_indices() {
        match ch {
            '(' => nesting += 1,
            ')' => {
                nesting -= 1;
                if nesting == 0 {
                    return Some((label_end, label_end + 2 + offset));
                }
            }
            _ => {}
        }
    }
    None
}

/// Wrap at whitespace when possible, retaining styles and grapheme clusters.
/// A grapheme wider than the entire viewport is omitted rather than spilling.
fn wrap(spans: Vec<Span<'static>>, width: usize) -> Vec<Line<'static>> {
    let mut cells = Vec::new();
    for span in &spans {
        for grapheme in span.styled_graphemes(Style::default()) {
            let cell_width = Span::raw(grapheme.symbol).width();
            if cell_width <= width {
                cells.push((grapheme.symbol.to_owned(), grapheme.style, cell_width));
            }
        }
    }
    let mut lines = Vec::new();
    let mut start = 0;
    while start < cells.len() {
        let mut end = start;
        let mut used = 0;
        let mut word_break = None;
        while end < cells.len() && used + cells[end].2 <= width {
            used += cells[end].2;
            if cells[end].0.chars().all(char::is_whitespace) {
                word_break = Some(end + 1);
            }
            end += 1;
        }
        if end < cells.len() {
            end = word_break.unwrap_or(end);
        }
        let mut row = Vec::new();
        for (symbol, style, _) in &cells[start..end] {
            if let Some(last) = row
                .last_mut()
                .filter(|s: &&mut Span<'static>| s.style == *style)
            {
                last.content.to_mut().push_str(symbol);
            } else {
                row.push(Span::styled(symbol.clone(), *style));
            }
        }
        lines.push(Line::from(row));
        start = end;
    }
    if lines.is_empty() {
        lines.push(Line::default());
    }
    lines
}

fn code_edge(rows: &mut Vec<Line<'static>>, width: usize, top: bool, theme: &Theme) {
    if width >= 5 {
        let (left, right) = if top { ("┌", "┐") } else { ("└", "┘") };
        rows.push(Line::from(Span::styled(
            format!("{left}{}{right}", "─".repeat(width - 2)),
            theme.code(),
        )));
    }
}

fn code_rows(
    rows: &mut Vec<Line<'static>>,
    spans: Vec<Span<'static>>,
    width: usize,
    theme: &Theme,
) {
    let inset = if width >= 5 { 4 } else { 0 };
    for row in wrap(spans, width - inset) {
        if inset == 0 {
            rows.push(row);
        } else {
            let padding = width - inset - row.width();
            let mut spans = vec![Span::styled("│ ", theme.code())];
            spans.extend(row.spans);
            spans.push(Span::styled(
                format!("{} │", " ".repeat(padding)),
                theme.code(),
            ));
            rows.push(Line::from(spans).style(theme.surface()));
        }
    }
}

#[cfg(test)]
#[path = "markdown_highlight_tests.rs"]
mod tests;

#[test]
fn markdown_shared_read_only() {
    let theme = Theme::default();
    let rows = render_markdown(
        "> [!TIP]\n> 中文**强** ~~old~~ $x$ [label](/private/a)\n```carousel\n![one](a.png)\n```\n```ets\nconst x = 1\n```",
        70,
        &theme,
    );
    let text = rows
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("TIP")
            && text.contains("中文强 old x label")
            && text.contains("one — a.png")
            && !text.contains("private"),
        "{text}"
    );
    assert!(
        rows.iter()
            .flat_map(|r| &r.spans)
            .any(|s| s.content == "old" && s.style.add_modifier.contains(Modifier::CROSSED_OUT))
    );
    assert!(
        rows.iter()
            .flat_map(|r| &r.spans)
            .any(|s| s.content == "const")
    );
}

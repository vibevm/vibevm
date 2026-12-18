//! Bounded block surfaces shared by live and reading layouts.
#![deny(unsafe_code)]
use super::{MarkdownEditor, Row, append, images, tokens::Projection};
use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::image_view;
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_core::{style::Style, text::Span};

pub(super) fn literal(text: &str, style: Style) -> Projection {
    let mut out = Projection::new(text);
    out.literal(text, 0, text.len(), style);
    out
}

pub(super) use super::super::fence_index::next_fence;

pub(super) fn literal_styled(
    text: &str,
    base: Style,
    runs: &[crate::commands::tree::tui::ui::editor::syntax::TokenRun],
    theme: &Theme,
) -> Projection {
    let mut out = literal(text, base);
    if runs.is_empty() {
        return out;
    }
    // Keep literal’s map and cell count. Only split spans at grapheme boundaries.
    out.spans.clear();
    let mut runs = runs.iter().peekable();
    let mut col = 0;
    for g in Span::raw(text).styled_graphemes(base) {
        while runs.peek().is_some_and(|r| r.local_chars.end <= col) {
            runs.next();
        }
        let style = runs
            .peek()
            .filter(|r| r.local_chars.contains(&col))
            .map_or(base, |r| base.patch(theme.syntax_style(r.token)));
        if let Some(span) = out.spans.last_mut().filter(|s| s.style == style) {
            span.content.to_mut().push_str(g.symbol);
        } else {
            out.spans.push(Span::styled(g.symbol.to_owned(), style));
        }
        col += g.symbol.chars().count();
    }
    out
}

fn clip(text: &str, width: usize, theme: &Theme) -> String {
    let safe = images::clip_metadata_with(text, width, theme.tier().uses_ascii_frames());
    let mut used = 0;
    Span::raw(&safe)
        .styled_graphemes(Style::default())
        .take_while(|g| {
            used += Span::raw(g.symbol).width();
            used <= width
        })
        .map(|g| g.symbol)
        .collect()
}

pub(super) fn edge(
    source: &str,
    width: usize,
    top: bool,
    label: &str,
    theme: &Theme,
) -> Projection {
    let mut out = Projection::new(source);
    if width == 0 {
        return out;
    }
    let (left, right) = if theme.tier().uses_ascii_frames() {
        ("+", "+")
    } else if top {
        ("╭", "╮")
    } else {
        ("╰", "╯")
    };
    let label = if label.is_empty() || width < 7 {
        String::new()
    } else {
        clip(&format!(" {label} "), width - 4, theme)
    };
    let length = Span::raw(&label).width();
    let dash = if theme.tier().uses_ascii_frames() {
        "-"
    } else {
        "─"
    };
    let text = if width == 1 {
        left.to_owned()
    } else {
        format!(
            "{left}{dash}{label}{}{right}",
            dash.repeat(width.saturating_sub(length + 3))
        )
    };
    out.replace(source, 0, source.len(), &text, theme.code());
    out
}

pub(super) fn is_rule(text: &str) -> bool {
    let text = text.trim();
    let mut chars = text.chars().filter(|ch| !ch.is_whitespace());
    let Some(marker) = chars.next().filter(|ch| matches!(ch, '-' | '*' | '_')) else {
        return false;
    };
    let tail: Vec<char> = chars.collect();
    tail.len() >= 2 && tail.iter().all(|ch| *ch == marker)
}

pub(super) fn rule(text: &str, width: usize, theme: &Theme) -> Projection {
    let mut out = Projection::new(text);
    out.replace(
        text,
        0,
        text.len(),
        &if theme.tier().uses_ascii_frames() {
            "-"
        } else {
            "─"
        }
        .repeat(width),
        theme.dim(),
    );
    out
}

pub(super) fn is_table(text: &str, editor: &MarkdownEditor, number: usize) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with('|')
        && trimmed.ends_with('|')
        && trimmed.matches('|').count() >= 2
        && editor.image_index.images_on_line(number).is_empty()
}

fn cells(text: &str) -> Vec<&str> {
    text.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

fn separator(text: &str) -> bool {
    cells(text).iter().all(|cell| {
        !cell.is_empty() && cell.contains('-') && cell.chars().all(|ch| matches!(ch, '-' | ':'))
    })
}

pub(super) fn table_widths(
    lines: &[String],
    width: usize,
    editor: &MarkdownEditor,
    start: usize,
) -> Vec<usize> {
    let mut widths = Vec::new();
    for (offset, line) in lines.iter().enumerate() {
        if !is_table(line, editor, start + offset) {
            break;
        }
        if separator(line) {
            continue;
        }
        for (index, cell) in cells(line).iter().enumerate() {
            if index >= widths.len() {
                widths.push(1);
            }
            widths[index] = widths[index].max(Span::raw(*cell).width());
        }
    }
    let available = width.saturating_sub(1 + widths.len() * 3);
    while widths.iter().sum::<usize>() > available {
        let Some((index, longest)) = widths.iter().enumerate().max_by_key(|(_, n)| **n) else {
            break;
        };
        if *longest <= 1 {
            break;
        }
        widths[index] -= 1;
    }
    widths
}

pub(super) fn table(text: &str, widths: &[usize], theme: &Theme) -> Projection {
    let rule = separator(text);
    let (bar, left, join, right, dash) = if theme.tier().uses_ascii_frames() {
        ("|", "+", "+", "+", "-")
    } else {
        ("│", "├", "┼", "┤", "─")
    };
    let mut output = String::from(if rule { left } else { bar });
    let values = cells(text);
    for (index, &width) in widths.iter().enumerate() {
        let cell = values.get(index).copied().unwrap_or_default();
        if rule {
            output.push_str(&dash.repeat(width + 2));
            output.push_str(if index + 1 == widths.len() {
                right
            } else {
                join
            });
        } else {
            let plain = super::tokens::project(cell, None, false, theme)
                .spans
                .into_iter()
                .map(|span| span.content.into_owned())
                .collect::<String>();
            let clipped = clip(&plain, width, theme);
            let padding = width.saturating_sub(Span::raw(&clipped).width());
            output.push_str(&format!(" {clipped}{} {bar}", " ".repeat(padding)));
        }
    }
    let mut out = Projection::new(text);
    out.replace(
        text,
        0,
        text.len(),
        &output,
        if rule { theme.dim() } else { theme.text() },
    );
    out
}

pub(super) fn append_image(
    rows: &mut Vec<Row>,
    editor: &MarkdownEditor,
    path: &str,
    alt: &str,
    width: usize,
    source: usize,
    theme: &Theme,
) {
    if let Some(entry) = editor.images.lookup(path)
        && let Some(image) = &entry.preview
    {
        let height = ((width as u64 * u64::from(image.height))
            / (u64::from(image.width).max(1) * 2))
            .clamp(6, 12) as u16;
        let area = Rect::new(0, 0, width as u16, height + 1);
        let mut pixels = Buffer::empty(area);
        pixels.set_style(area, theme.surface());
        image_view::draw(area, image, theme, &mut pixels);
        // Drop the renderer's technical metadata row; the editorial caption follows.
        for y in 0..height {
            let cells = (0..width as u16).map(|x| pixels[(x, y)].clone()).collect();
            rows.push(Row {
                line: Line::default(),
                pixels: cells,
                source,
                first: false,
                columns: Vec::new(),
            });
        }
    } else {
        let message = editor
            .images
            .lookup(path)
            .map_or("Image not found", |entry| entry.message);
        let label = format!(
            "[ Image not found: {} {} {} ]",
            images::clip_metadata_with(
                path,
                width.saturating_sub(8),
                theme.tier().uses_ascii_frames()
            ),
            if theme.tier().uses_ascii_frames() {
                "-"
            } else {
                "—"
            },
            message
        );
        let mut ignored = None;
        append(
            rows,
            edge("", width, true, "Image", theme),
            width,
            source,
            None,
            &mut ignored,
        );
        append(
            rows,
            literal(&label, theme.dim()),
            width,
            source,
            None,
            &mut ignored,
        );
        append(
            rows,
            edge("", width, false, "", theme),
            width,
            source,
            None,
            &mut ignored,
        );
    }
    if !alt.is_empty() {
        let ascii = theme.tier().uses_ascii_frames();
        let expanded;
        let alt = if ascii {
            expanded = alt.replace("…", "...");
            &expanded
        } else {
            alt
        };
        let caption = images::clip_metadata_with(alt, width, ascii);
        let padding = width.saturating_sub(Span::raw(&caption).width()) / 2;
        rows.push(Row {
            line: Line::from(Span::styled(
                format!("{}{caption}", " ".repeat(padding)),
                theme.dim(),
            )),
            pixels: Vec::new(),
            source,
            first: false,
            columns: Vec::new(),
        });
    }
}

#[test]
fn images_and_fences_break_table_widths_in_both_directions() {
    use super::{PreviewMode, pane};
    use crate::commands::tg_i18n::UiLang;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};

    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 80, 24);
    let narrow_row = |text: String| {
        let mut editor = MarkdownEditor::new(text, "Draft", UiLang::En);
        let mut buf = Buffer::empty(area);
        pane(&mut editor, area, &mut buf, &theme, PreviewMode::Reading);
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .find(|row| row.contains(" a "))
            .expect("narrow table row")
    };
    let narrow = "| a | b |\n| --- | --- |";
    let wide = "| very_wide_column | second |\n| --- | --- |";
    let expected = narrow_row(narrow.to_owned());
    for separator in [
        "![alt](pic.png)",
        "| ![alt](pic.png) | x |",
        "```\ncode\n```",
    ] {
        assert_eq!(
            narrow_row(format!("{wide}\n{separator}\n{narrow}")),
            expected
        );
        assert_eq!(
            narrow_row(format!("{narrow}\n{separator}\n{wide}")),
            expected
        );
    }
}

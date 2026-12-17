//! Pure document layout: every scroll offset and cursor coordinate counts visual rows/cells.
#![deny(unsafe_code)]
use super::{MarkdownEditor, PreviewMode, images};
use crate::commands::tree::tui::theme::{Role, Theme, Tier};
use ratatui_core::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
};
#[path = "body_blocks.rs"]
mod blocks;
#[cfg(test)]
#[path = "body_tests.rs"]
mod tests;
#[path = "body_tokens.rs"]
mod tokens;

struct Row {
    line: Line<'static>,
    pixels: Vec<Cell>,
    source: usize,
    first: bool,
    columns: Vec<usize>,
}

/// The caller supplies the centered writing column, excluding toolbar and footer.
pub(super) fn draw(editor: &mut MarkdownEditor, area: Rect, buf: &mut Buffer, theme: &Theme) {
    editor.last_layout_lines = 0;
    pane(editor, area, buf, theme, editor.mode);
}
pub(super) fn pane(
    editor: &mut MarkdownEditor,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    mode: PreviewMode,
) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            buf[(x, y)].reset();
            buf[(x, y)].set_style(theme.surface());
        }
    }
    let source = mode == PreviewMode::Source;
    let reading = mode == PreviewMode::Reading;
    let digits = editor.line_count().to_string().len();
    let gutter = if source {
        (digits + 2).min(usize::from(area.width.saturating_sub(1)))
    } else {
        usize::from(editor.telegram_mode() && area.width > 2) * 2
    };
    let width = usize::from(area.width) - gutter;
    if !reading {
        editor.viewport_width = width as u16;
    }
    let mut rows = Vec::new();
    let mut cursor = None;
    let total = editor.line_count();
    let height = usize::from(area.height);
    let bounded = total > height.saturating_mul(2).saturating_add(16);
    let follow = reading && (editor.mode == PreviewMode::Split || editor.search.open);
    let scroll = if reading {
        editor.preview_scroll
    } else {
        editor.scroll_row
    };
    let anchor = if follow || !reading && !editor.mouse_scrolled {
        editor.cursor_row
    } else {
        scroll
    }
    .min(total - 1);
    let (window_start, window_end) = if bounded {
        (
            anchor.saturating_sub(height),
            (anchor + height + 8).min(total),
        )
    } else {
        (0, total)
    };
    editor.last_layout_lines += window_end - window_start;
    let lines: Vec<_> = (window_start..window_end)
        .map(|n| editor.line_text(n))
        .collect();
    let mut fence = editor.fences.fence_before(window_start);
    let mut table = Vec::new();
    for (index, text) in lines.iter().enumerate() {
        let number = window_start + index;
        let focused = !reading && number == editor.cursor_row;
        let byte = focused.then(|| tokens::byte_at(text, editor.cursor_col));
        let before = rows.len();
        let next = blocks::next_fence(fence, text);
        let table_row = !source
            && fence.is_none()
            && next.is_none()
            && !editor.telegram_mode()
            && blocks::is_table(text, editor, number);
        if !table_row {
            table.clear();
        }
        if source {
            let projection = if fence.is_some() || next.is_some() {
                blocks::literal(text, theme.code())
            } else {
                tokens::project(text, byte, true, theme)
            };
            append(
                &mut rows,
                projection,
                width,
                number,
                focused.then_some(editor.cursor_col),
                &mut cursor,
            );
        } else if fence.is_some() || next.is_some() {
            if fence != next {
                let line = if focused {
                    blocks::literal(text, theme.code())
                } else {
                    let label = if fence.is_none() {
                        text.trim_start().trim_start_matches(['`', '~']).trim()
                    } else {
                        ""
                    };
                    blocks::edge(text, width, fence.is_none(), label, theme)
                };
                append(
                    &mut rows,
                    line,
                    width,
                    number,
                    focused.then_some(editor.cursor_col),
                    &mut cursor,
                );
            } else {
                append_code(
                    &mut rows,
                    text,
                    width,
                    number,
                    focused.then_some(editor.cursor_col),
                    &mut cursor,
                    theme,
                );
            }
        } else {
            let image_tokens = editor.image_index.images_on_line(number);
            if !image_tokens.is_empty() {
                // Preserve surrounding text instead of silently consuming an image-bearing line.
                let mut at = 0;
                if focused {
                    append_box(
                        &mut rows,
                        text,
                        width,
                        number,
                        editor.cursor_col,
                        &mut cursor,
                        theme,
                    );
                }
                for image in image_tokens {
                    if !focused && image.start > at {
                        let projection =
                            tokens::project(&text[at..image.start], None, false, theme);
                        append(&mut rows, projection, width, number, None, &mut cursor);
                    }
                    blocks::append_image(
                        &mut rows,
                        editor,
                        &image.path,
                        &image.alt,
                        width,
                        number,
                        theme,
                    );
                    at = image.end;
                }
                if !focused && at < text.len() {
                    append(
                        &mut rows,
                        tokens::project(&text[at..], None, false, theme),
                        width,
                        number,
                        None,
                        &mut cursor,
                    );
                }
            } else if blocks::is_rule(text) && !focused {
                append(
                    &mut rows,
                    blocks::rule(text, width, theme),
                    width,
                    number,
                    None,
                    &mut cursor,
                );
            } else if table_row {
                if table.is_empty() {
                    table = blocks::table_widths(&lines[index..], width, editor, number);
                }
                let projection = if focused {
                    tokens::project(text, byte, false, theme)
                } else {
                    blocks::table(text, &table, theme)
                };
                append(
                    &mut rows,
                    projection,
                    width,
                    number,
                    focused.then_some(editor.cursor_col),
                    &mut cursor,
                );
            } else {
                append(
                    &mut rows,
                    tokens::project(text, byte, false, theme),
                    width,
                    number,
                    focused.then_some(editor.cursor_col),
                    &mut cursor,
                );
            }
        }
        fence = next;
        if let Some(first) = rows.get_mut(before) {
            first.first = true;
        }
    }
    let maximum = rows.len().saturating_sub(height);
    // Large windows store a logical line between frames. Translate it into
    // this window’s visual coordinates before applying caret visibility.
    let mut start = if bounded {
        rows.partition_point(|r| r.source < scroll)
    } else {
        scroll
    }
    .min(maximum);
    if let Some((_, y)) = cursor.filter(|_| !editor.mouse_scrolled) {
        if y < start {
            start = y;
        } else if y >= start + height {
            start = y + 1 - height;
        }
    }
    if follow {
        start = rows
            .partition_point(|r| r.source < editor.cursor_row)
            .saturating_sub(height / 2)
            .min(maximum);
    } else if reading {
        editor.preview_scroll = if bounded { rows[start].source } else { start };
    } else {
        editor.scroll_row = if bounded { rows[start].source } else { start };
    }
    for (dy, row) in rows.iter().skip(start).take(height).enumerate() {
        let y = area.y + dy as u16;
        let issue =
            editor.telegram_mode() && editor.metrics.issue_index_on_line(row.source + 1).is_some();
        if gutter > 0 {
            let marker = if !issue {
                " "
            } else if theme.tier().uses_ascii_frames() {
                "!"
            } else {
                "⚠"
            };
            let label = if source && row.first {
                format!("{:>digits$}{marker} ", row.source + 1)
            } else if source {
                " ".repeat(gutter)
            } else {
                format!("{marker} ")
            };
            buf.set_stringn(
                area.x,
                y,
                label,
                gutter,
                if source && row.source == editor.cursor_row {
                    theme.accent().add_modifier(Modifier::BOLD)
                } else if issue {
                    theme.warning()
                } else {
                    theme.text().fg(theme.color(Role::Subtext))
                },
            );
        }
        let x = area.x + gutter as u16;
        if !reading {
            let end = lines[row.source - window_start].chars().count();
            for dx in 0..width {
                let col = row.columns.get(dx).copied().unwrap_or(end).min(end);
                editor
                    .mouse_cells
                    .push((Rect::new(x + dx as u16, y, 1, 1), row.source, col));
            }
        }
        if row.pixels.is_empty() {
            buf.set_line(x, y, &row.line, width as u16);
        } else {
            for (dx, cell) in row.pixels.iter().take(width).enumerate() {
                buf[(x + dx as u16, y)] = cell.clone();
            }
        }
    }
    // A clipped first line starts mid-wrap: mark its continuation without hiding text.
    if start > 0 && !rows[start].first && !reading && cursor != Some((0, start)) {
        buf[(area.x + gutter as u16, area.y)]
            .set_style(theme.accent().add_modifier(Modifier::REVERSED));
    }
    if let Some((x, y)) = cursor
        && y >= start
        && y < start + height
        && x < width
    {
        let screen_y = area.y + (y - start) as u16;
        let mut caret = theme.selection();
        if theme.tier() == Tier::T0 {
            caret = caret.add_modifier(Modifier::REVERSED | Modifier::UNDERLINED);
        } else {
            buf.set_style(
                Rect::new(area.x, screen_y, area.width, 1),
                ratatui_core::style::Style::new().bg(theme.color(Role::Surface1)),
            );
        }
        buf[(
            area.x + gutter as u16 + x as u16,
            area.y + (y - start) as u16,
        )]
            .set_style(caret.add_modifier(Modifier::UNDERLINED | Modifier::BOLD));
    }
    if let Some(range) = editor.selection() {
        use ratatui_core::style::Style;
        let style = if theme.tier() == Tier::T0 {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
                .bg(theme.color(Role::Accent))
                .fg(theme.color(Role::Base))
        };
        for (dy, row) in rows.iter().skip(start).take(height).enumerate() {
            for (dx, &col) in row.columns.iter().take(width).enumerate() {
                if range.contains(&(row.source, col)) {
                    buf[(area.x + gutter as u16 + dx as u16, area.y + dy as u16)].set_style(style);
                }
            }
        }
    }
}

fn append(
    rows: &mut Vec<Row>,
    projection: tokens::Projection,
    width: usize,
    source: usize,
    character: Option<usize>,
    cursor: &mut Option<(usize, usize)>,
) {
    let cursor_cell = character
        .and_then(|index| projection.map.get(index))
        .copied();
    let mut line = Vec::new();
    let mut used = 0;
    let mut total = 0;
    let mut columns = Vec::new();
    let mut inverse = vec![None; projection.map.iter().copied().max().unwrap_or(0) + 1];
    for (character, cell) in projection.map.iter().copied().enumerate() {
        if inverse[cell].is_none() {
            inverse[cell] = Some(character);
        }
    }
    let mut previous = 0;
    for cell in &mut inverse {
        previous = cell.unwrap_or(previous);
        *cell = Some(previous);
    }
    for span in &projection.spans {
        for g in span.styled_graphemes(ratatui_core::style::Style::default()) {
            let size = Span::raw(g.symbol).width();
            if size > width {
                continue;
            }
            if used + size > width {
                rows.push(Row {
                    line: Line::from(line),
                    pixels: Vec::new(),
                    source,
                    first: false,
                    columns: std::mem::take(&mut columns),
                });
                line = Vec::new();
                used = 0;
            }
            if cursor_cell == Some(total) && cursor.is_none() {
                *cursor = Some((used, rows.len()));
            }
            let character = inverse.get(total).copied().flatten().unwrap_or(0);
            columns.extend(std::iter::repeat_n(character, size));
            line.push(Span::styled(g.symbol.to_owned(), g.style));
            used += size;
            total += size;
        }
    }
    if cursor_cell == Some(total) && cursor.is_none() {
        if used == width {
            rows.push(Row {
                line: Line::from(line),
                pixels: Vec::new(),
                source,
                first: false,
                columns: std::mem::take(&mut columns),
            });
            line = Vec::new();
            used = 0;
        }
        *cursor = Some((used, rows.len()));
    }
    rows.push(Row {
        line: Line::from(line),
        pixels: Vec::new(),
        source,
        first: false,
        columns: std::mem::take(&mut columns),
    });
}

fn append_code(
    rows: &mut Vec<Row>,
    text: &str,
    width: usize,
    source: usize,
    character: Option<usize>,
    cursor: &mut Option<(usize, usize)>,
    theme: &Theme,
) {
    if width < 5 {
        append(
            rows,
            blocks::literal(text, theme.code()),
            width,
            source,
            character,
            cursor,
        );
        return;
    }
    let mut inside = Vec::new();
    let mut local = None;
    append(
        &mut inside,
        blocks::literal(text, theme.code()),
        width - 4,
        source,
        character,
        &mut local,
    );
    if let Some((x, y)) = local {
        *cursor = Some((x + 2, rows.len() + y));
    }
    for row in inside {
        let mut columns = vec![0; 2];
        columns.extend(row.columns.iter().copied());
        let padding = (width - 4).saturating_sub(row.line.width());
        let bar = if theme.tier().uses_ascii_frames() {
            "|"
        } else {
            "│"
        };
        let mut spans = vec![Span::styled(format!("{bar} "), theme.code())];
        spans.extend(row.line.spans);
        spans.push(Span::styled(
            format!("{} {bar}", " ".repeat(padding)),
            theme.code(),
        ));
        rows.push(Row {
            line: Line::from(spans),
            pixels: Vec::new(),
            source,
            first: false,
            columns,
        });
    }
}

fn append_box(
    rows: &mut Vec<Row>,
    text: &str,
    width: usize,
    source: usize,
    character: usize,
    cursor: &mut Option<(usize, usize)>,
    theme: &Theme,
) {
    if width < 5 {
        append(
            rows,
            tokens::project(text, Some(tokens::byte_at(text, character)), true, theme),
            width,
            source,
            Some(character),
            cursor,
        );
        return;
    }
    append(
        rows,
        blocks::edge("", width, true, "Image markdown", theme),
        width,
        source,
        None,
        cursor,
    );
    let mut inside = Vec::new();
    let mut local_cursor = None;
    append(
        &mut inside,
        tokens::project(text, Some(tokens::byte_at(text, character)), true, theme),
        width - 4,
        source,
        Some(character),
        &mut local_cursor,
    );
    if let Some((x, y)) = local_cursor {
        *cursor = Some((x + 2, rows.len() + y));
    }
    for row in inside {
        let mut columns = vec![0; 2];
        columns.extend(row.columns.iter().copied());
        let padding = (width - 4).saturating_sub(row.line.width());
        let bar = if theme.tier().uses_ascii_frames() {
            "|"
        } else {
            "│"
        };
        let mut spans = vec![Span::styled(format!("{bar} "), theme.accent())];
        spans.extend(row.line.spans);
        spans.push(Span::styled(
            format!("{} {bar}", " ".repeat(padding)),
            theme.accent(),
        ));
        rows.push(Row {
            line: Line::from(spans),
            pixels: Vec::new(),
            source,
            first: false,
            columns,
        });
    }
    append(
        rows,
        blocks::edge("", width, false, "", theme),
        width,
        source,
        None,
        cursor,
    );
}

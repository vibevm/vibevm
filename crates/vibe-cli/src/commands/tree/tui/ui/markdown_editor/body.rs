//! Pure document layout: every scroll offset and cursor coordinate counts visual rows/cells.
use super::{MarkdownEditor, PreviewMode, images};
use crate::commands::tree::tui::{theme::Theme, ui::image_view};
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
    let source = editor.mode == PreviewMode::Source;
    let reading = editor.mode == PreviewMode::Reading;
    let digits = editor.lines.len().to_string().len();
    let gutter = if source {
        (digits + 2).min(usize::from(area.width.saturating_sub(1)))
    } else {
        usize::from(editor.telegram_mode() && area.width > 2) * 2
    };
    let width = usize::from(area.width) - gutter;
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut fence = None;
    let mut table = Vec::new();
    for (number, text) in editor.lines.iter().enumerate() {
        let focused = !reading && number == editor.cursor_row;
        let byte = focused.then(|| tokens::byte_at(text, editor.cursor_col));
        let before = rows.len();
        let next = blocks::next_fence(fence, text);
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
            let image_tokens = images::extract_images(text);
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
                    append_image(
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
            } else if blocks::is_table(text) && !editor.telegram_mode() {
                if table.is_empty() {
                    table = blocks::table_widths(&editor.lines[number..], width);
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
                table.clear();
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
    let height = usize::from(area.height);
    let maximum = rows.len().saturating_sub(height);
    let mut start = if reading {
        editor.preview_scroll
    } else {
        editor.scroll_row
    }
    .min(maximum);
    if let Some((_, y)) = cursor.filter(|_| !editor.mouse_scrolled) {
        if y < start {
            start = y;
        } else if y >= start + height {
            start = y + 1 - height;
        }
    }
    if reading {
        editor.preview_scroll = start;
    } else {
        editor.scroll_row = start;
    }
    for (dy, row) in rows.iter().skip(start).take(height).enumerate() {
        let y = area.y + dy as u16;
        let issue = editor.telegram_mode()
            && editor.diagnostics.as_ref().is_some_and(|report| {
                report
                    .issues
                    .iter()
                    .any(|issue| issue.line == row.source + 1)
            });
        if gutter > 0 {
            let marker = if issue { "⚠" } else { " " };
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
                if issue {
                    theme.warning()
                } else {
                    theme.editor_gutter()
                },
            );
        }
        let x = area.x + gutter as u16;
        for dx in 0..width {
            let col = row
                .columns
                .get(dx)
                .copied()
                .unwrap_or_else(|| editor.lines[row.source].chars().count());
            editor
                .mouse_cells
                .push((Rect::new(x + dx as u16, y, 1, 1), row.source, col));
        }
        if row.pixels.is_empty() {
            buf.set_line(x, y, &row.line, width as u16);
        } else {
            for (dx, cell) in row.pixels.iter().take(width).enumerate() {
                buf[(x + dx as u16, y)] = cell.clone();
            }
        }
    }
    if let Some((x, y)) = cursor
        && y >= start
        && y < start + height
        && x < width
    {
        buf[(
            area.x + gutter as u16 + x as u16,
            area.y + (y - start) as u16,
        )]
            .set_style(theme.selection().add_modifier(Modifier::REVERSED));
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
        let mut spans = vec![Span::styled("│ ", theme.code())];
        spans.extend(row.line.spans);
        spans.push(Span::styled(
            format!("{} │", " ".repeat(padding)),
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
    if width < 4 {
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
        let mut spans = vec![Span::styled("│ ", theme.accent())];
        spans.extend(row.line.spans);
        spans.push(Span::styled(
            format!("{} │", " ".repeat(padding)),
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

fn append_image(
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
            "[ Image not found: {} — {} ]",
            images::clip_metadata(path, width.saturating_sub(8)),
            message
        );
        let mut ignored = None;
        append(
            rows,
            blocks::edge("", width, true, "Image", theme),
            width,
            source,
            None,
            &mut ignored,
        );
        append(
            rows,
            blocks::literal(&label, theme.dim()),
            width,
            source,
            None,
            &mut ignored,
        );
        append(
            rows,
            blocks::edge("", width, false, "", theme),
            width,
            source,
            None,
            &mut ignored,
        );
    }
    if !alt.is_empty() {
        let caption = images::clip_metadata(alt, width);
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

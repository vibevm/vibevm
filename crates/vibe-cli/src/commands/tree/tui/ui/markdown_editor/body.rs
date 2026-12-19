//! Pure document layout: every scroll offset and cursor coordinate counts visual rows/cells.
#![deny(unsafe_code)]
use super::{MarkdownEditor, PreviewMode, images};
use crate::commands::tree::tui::theme::{Role, Theme, Tier};
use crate::commands::tree::tui::ui::system::style::SystemStyle;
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

pub(super) struct Row {
    pub(super) line: Line<'static>,
    pub(super) pixels: Vec<Cell>,
    pub(super) source: usize,
    pub(super) first: bool,
    pub(super) columns: Vec<usize>,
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
    let surface = theme.surface();
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            buf[(x, y)].reset();
            buf[(x, y)].set_style(surface);
        }
    }
    let source = mode == PreviewMode::Source;
    let reading = mode == PreviewMode::Reading;
    let digits = editor.line_count().to_string().len();
    let gutter = if editor.zen {
        0
    } else if source {
        (digits + 2).min(usize::from(area.width.saturating_sub(1)))
    } else {
        usize::from(editor.telegram_mode() && area.width > 2) * 2
    };
    let width = usize::from(area.width) - gutter;
    if !reading {
        editor.viewport_width.cells = width as u16;
        editor.viewport_width.tier = Some(theme.tier());
        editor.viewport_width.split_source = editor.mode == PreviewMode::Split && source;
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
        let fence_body = || {
            let runs = editor.fence_syntax.runs_for_line(number);
            let base = if runs.is_some() {
                theme.code().fg(theme.color(Role::Text))
            } else {
                theme.code()
            };
            blocks::literal_styled(text, base, runs.unwrap_or_default(), theme)
        };
        if source {
            let projection = if fence.is_some() && fence == next {
                fence_body()
            } else if fence.is_some() || next.is_some() {
                blocks::literal(text, theme.code())
            } else {
                tokens::project(text, byte, true, theme)
            };
            append_projected(
                &mut rows,
                projection,
                fence.is_none() && next.is_none() && prose(editor, text, number),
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
                    fence_body(),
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
                        append_projected(
                            &mut rows,
                            projection,
                            true,
                            width,
                            number,
                            None,
                            &mut cursor,
                        );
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
                    append_projected(
                        &mut rows,
                        tokens::project(&text[at..], None, false, theme),
                        true,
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
                append_projected(
                    &mut rows,
                    tokens::project(text, byte, false, theme),
                    prose(editor, text, number),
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
    let focus = (editor.zen_dim && theme.tier() != Tier::T0).then(|| {
        let line = if reading {
            rows[start].source
        } else {
            editor.cursor_row
        };
        let line = line.clamp(window_start, window_end - 1);
        let content = |n: usize| lines[n - window_start].trim();
        let boundary = |n: usize| {
            let text = content(n);
            text.is_empty()
                || text.starts_with(['#', '>'])
                || text.starts_with("- ")
                || text.starts_with("* ")
        };
        editor.fences.block(line).unwrap_or_else(|| {
            super::super::system::focus::paragraph(line, window_start..window_end, boundary)
        })
    });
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
                    SystemStyle(theme).heading()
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
        if focus.as_ref().is_some_and(|r| !r.contains(&row.source)) {
            crate::commands::tree::tui::theme::focus::mute(
                buf,
                Rect::new(x, y, width as u16, 1),
                theme,
            );
        }
    }
    // A clipped first line starts mid-wrap: mark its continuation without hiding text.
    if start > 0 && !rows[start].first && !reading && cursor != Some((0, start)) {
        buf[(area.x + gutter as u16, area.y)]
            .set_style(theme.context_muted().add_modifier(Modifier::REVERSED));
    }
    if let Some((x, y)) = cursor
        && y >= start
        && y < start + height
        && x < width
    {
        let screen_y = area.y + (y - start) as u16;
        let mut caret = SystemStyle(theme).active();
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
            SystemStyle(theme).active()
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

fn prose(editor: &MarkdownEditor, text: &str, number: usize) -> bool {
    !blocks::is_rule(text) && (editor.telegram_mode() || !blocks::is_table(text, editor, number))
}

fn append(
    rows: &mut Vec<Row>,
    projection: tokens::Projection,
    width: usize,
    source: usize,
    character: Option<usize>,
    cursor: &mut Option<(usize, usize)>,
) {
    append_projected(rows, projection, false, width, source, character, cursor);
}

fn append_projected(
    rows: &mut Vec<Row>,
    projection: tokens::Projection,
    word_wrap: bool,
    width: usize,
    source: usize,
    character: Option<usize>,
    cursor: &mut Option<(usize, usize)>,
) {
    super::visual_layout::append(
        rows,
        projection.spans,
        &projection.map,
        word_wrap,
        width,
        source,
        character,
        cursor,
    );
}

// Keep the private token and block implementations behind the same pane boundary as draw.
pub(super) fn editable_line(
    editor: &MarkdownEditor,
    number: usize,
    theme: &Theme,
) -> (Vec<Span<'static>>, Vec<usize>, bool, usize) {
    let text = editor.line_text(number);
    let source = editor.mode == PreviewMode::Source
        || (editor.mode == PreviewMode::Split && editor.viewport_width.split_source);
    let fence = editor.fences.fence_before(number);
    let next = blocks::next_fence(fence, &text);
    let code = fence.is_some() || next.is_some();
    let image = !source && !code && !editor.image_index.images_on_line(number).is_empty();
    let framed = !source && (image || (code && fence == next)) && editor.viewport_width.cells >= 5;
    let cursor = (number == editor.cursor_row).then(|| tokens::byte_at(&text, editor.cursor_col));
    let projection = if code {
        blocks::literal(&text, theme.code())
    } else {
        tokens::project(&text, cursor, source || image, theme)
    };
    (
        projection.spans,
        projection.map,
        !code && !image && prose(editor, &text, number),
        if framed { 2 } else { 0 },
    )
}

fn append_code(
    rows: &mut Vec<Row>,
    projection: tokens::Projection,
    width: usize,
    source: usize,
    character: Option<usize>,
    cursor: &mut Option<(usize, usize)>,
    theme: &Theme,
) {
    if width < 5 {
        append(rows, projection, width, source, character, cursor);
        return;
    }
    let mut inside = Vec::new();
    let mut local = None;
    append(
        &mut inside,
        projection,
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
        let mut spans = vec![Span::styled(format!("{bar} "), theme.ref_badge())];
        spans.extend(row.line.spans);
        spans.push(Span::styled(
            format!("{} {bar}", " ".repeat(padding)),
            theme.ref_badge(),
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

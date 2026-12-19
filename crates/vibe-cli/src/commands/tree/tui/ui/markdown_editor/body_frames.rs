#![deny(unsafe_code)]
//! Framed sub-blocks of a pane: fenced code bodies and the focused image source box.
use super::{Row, append, blocks, tokens};
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::text::{Line, Span};

pub(super) fn append_code(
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

pub(super) fn append_box(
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

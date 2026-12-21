#![deny(unsafe_code)]

use super::{
    EditorPosition, RevealPolicy, TextEditorWidget, VirtualRow, WrapMode, widget_page::LineMarks,
    wrap::VisualRow,
};
use crate::commands::tree::tui::theme::{Role, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier};
use smallvec::SmallVec;
use std::ops::Range;

pub(crate) trait BlockRowRenderer: Send + Sync {
    fn render_block_row(
        &self,
        owner_line: usize,
        block_id: u64,
        row_index: usize,
        area: Rect,
        theme: &Theme,
        buf: &mut Buffer,
    );
}

pub(crate) fn draw_editor(w: &mut TextEditorWidget, area: Rect, theme: &Theme, buf: &mut Buffer) {
    w.layout_cache.reset_frame_stats();
    w.last_cursor_screen = None;
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    let total = w.doc.len_lines();
    let text = text_rect(w, area, theme);
    let height = text.height;
    let status = height < area.height;
    let gutter = text.x - area.x;
    // The sheet's right padding sits between the text and the right margin.
    let pad = w.page.sheet.unwrap_or(0).min(area.right() - text.right());
    let right = area.right() - text.right() - pad;
    w.page_size = height.into();
    w.follow_page(text.width, theme.tier() == Tier::T0);
    let sel = w.selections.primary();
    let (line, col) = w.doc.line_col(sel.head);
    let focus = (w.zen_dim && theme.tier() != Tier::T0).then(|| {
        let h = usize::from(height);
        super::super::system::focus::paragraph(
            line,
            line.saturating_sub(h)..(line + h + 1).min(total),
            |n| {
                w.doc
                    .rope()
                    .line(n)
                    .chars()
                    .take(usize::from(text.width) + 1)
                    .all(char::is_whitespace)
            },
        )
    });
    // Clear only our pane, including blank gutters, continuations and space below EOF.
    let surface = if w.page.enabled {
        Some(theme.page())
    } else {
        w.surface_fill.then(|| theme.surface())
    };
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let cell = &mut buf[(x, y)];
            cell.reset();
            if let Some(style) = surface {
                cell.set_style(style);
            }
        }
    }
    let mut y = text.y;
    let mut skip = w.scroll_subrow();
    let mut vrow = w.scroll_top;
    let mut number = String::new();
    while y < text.bottom() {
        let Some(row) = w.projection.row_at(total, vrow) else {
            break;
        };
        vrow = vrow.saturating_add(1);
        let VirtualRow::DocLine(index) = row else {
            skip = 0;
            let mut label = match (row, &w.block_renderer) {
                (VirtualRow::Filler { label, .. }, _) => label,
                (
                    VirtualRow::BlockRow {
                        owner_line,
                        block_id,
                        row_index,
                    },
                    Some(renderer),
                ) if text.width > 0 => {
                    renderer.render_block_row(
                        owner_line,
                        block_id,
                        row_index,
                        Rect::new(text.x, y, text.width, 1),
                        theme,
                        buf,
                    );
                    y += 1;
                    continue;
                }
                (VirtualRow::BlockRow { .. }, _) => "[block]".into(),
                _ => unreachable!(),
            };
            if theme.tier() == Tier::T0 {
                label.retain(|c| c.is_ascii_graphic() || c == ' ');
            }
            if text.width > 0 {
                buf.set_stringn(text.x, y, label, text.width.into(), theme.dim());
            }
            y += 1;
            continue;
        };
        if index >= total {
            break;
        }
        let start = w.doc.line_to_char(index);
        let active = active_ranges(w, index);
        let spans = w.decorations.collect_line(w.doc.rope(), index, theme);
        let marks = w.line_marks(index, theme);
        let layout = w.layout_cache.get_or_layout(
            w.doc.rope(),
            index,
            &spans,
            w.reveal_policy,
            &active,
            w.wrap_mode,
            text.width,
            w.tab_width,
            theme.text(),
        );

        let cursor = (index == line).then(|| layout.raw_to_visual(col));
        let rows = layout.rows.len();
        let left = if w.wrap_mode == WrapMode::None {
            w.scroll_left
        } else {
            0
        };
        // Keep original subrow indices for gutter and caret mapping.
        let first = std::mem::take(&mut skip);
        for (sub, visual) in layout.rows.iter().enumerate().skip(first) {
            if y >= text.bottom() {
                break;
            }
            if sub == 0 && w.page.enabled {
                w.first_rows.push((y, index));
            }
            if gutter > 0 {
                let style = w
                    .gutter
                    .format_row(&row, sub, Some(line), total, theme, &mut number);
                if w.page.enabled {
                    number = if sub == 0 {
                        format!("{:>width$} ", index + 1, width = usize::from(gutter - 1))
                    } else {
                        String::new()
                    };
                }
                buf.set_stringn(area.x, y, &number, gutter.into(), style);
            }
            if !w.page.enabled
                && w.highlight_cursor_line
                && theme.tier() != Tier::T0
                && index == line
            {
                buf.set_style(
                    Rect::new(text.x, y, text.width, 1),
                    ratatui_core::style::Style::new().bg(theme.color(Role::Surface1)),
                );
            }
            let selected = sel.start().saturating_sub(start)..sel.end().saturating_sub(start);
            let row_rect = Rect::new(text.x, y, text.width, 1);
            paint_row(buf, row_rect, visual, left, selected, theme, marks.as_ref());
            if let Some(m) = &marks {
                let end = visual.width.saturating_sub(left);
                if sub + 1 == rows
                    && visual.width >= left
                    && (end < text.width || (end == text.width && pad > 0))
                    && let Some(glyph) = m.end()
                {
                    buf[(text.x + end, y)].set_symbol(glyph).set_style(m.mark);
                }
                if sub > 0 && gutter > 0 {
                    buf[(text.x - 1, y)]
                        .set_symbol(m.continuation())
                        .set_style(m.mark);
                }
            }
            if w.page.sheet.is_some_and(|pad| pad > 0) && w.wrap_mode == WrapMode::None {
                if let Some(m) = &marks {
                    m.overflow(buf, row_rect, gutter, visual.width, left);
                }
            }
            if focus.as_ref().is_some_and(|r| !r.contains(&index)) {
                crate::commands::tree::tui::theme::focus::mute(
                    buf,
                    Rect::new(text.x, y, text.width, 1),
                    theme,
                );
            }
            if let Some((r, x)) = cursor
                && r == sub
                && x >= left
                && text.width > 0
                && (x - left < text.width || w.page.enabled)
            {
                let pos = (
                    text.x + (x - left).min(text.width - 1 + u16::from(pad > 0)),
                    y,
                );
                w.last_cursor_screen = Some(pos);
                if w.paint_caret {
                    if theme.tier() == Tier::T0 || (w.page.enabled && theme.tier() == Tier::T1) {
                        buf[pos]
                            .modifier
                            .insert(Modifier::REVERSED | Modifier::UNDERLINED);
                    } else {
                        buf[pos].set_style(theme.selection().remove_modifier(Modifier::REVERSED));
                    }
                }
            }
            y += 1;
        }
    }
    if right > 0 {
        w.right_margin.render_column(
            Rect::new(area.right() - right, area.y, right, height),
            w.projection.total_rows(total),
            w.scroll_top,
            vrow.saturating_sub(w.scroll_top),
            &w.markers,
            theme,
            buf,
        );
    }
    if w.page.enabled && right > 0 {
        for y in area.y..text.bottom() {
            for x in area.right() - right..area.right() {
                let cell = &mut buf[(x, y)];
                cell.bg = theme.canvas().bg.unwrap_or_default();
                // Keep the overview thumb and markers, not a frame along the paper.
                if right == 1 && matches!(cell.symbol(), "│" | "|") {
                    cell.set_char(' ');
                }
            }
        }
    }
    if status {
        let eol = w.doc.eol().label();
        let dirty = if w.doc.dirty() { " *" } else { "" };
        let bar = Rect::new(area.x, text.bottom(), area.width, 1);
        buf.set_style(bar, theme.status_bar());
        buf.set_stringn(
            bar.x,
            bar.y,
            format!(" {}:{}  {eol}{dirty}", line + 1, col + 1),
            bar.width.into(),
            theme.status_bar(),
        );
    }
}

pub(super) fn paint_row(
    buf: &mut Buffer,
    area: Rect,
    row: &VisualRow,
    left: u16,
    selected: Range<usize>,
    theme: &Theme,
    marks: Option<&LineMarks>,
) {
    // Only file sheets provide line marks, even when marks are off.
    let page = marks.map(|_| theme.page());
    let mut column = usize::from(row.indent);
    let left = usize::from(left);
    for cell in &row.cells {
        let at = column;
        column += usize::from(cell.width);
        if at >= left + usize::from(area.width) {
            break;
        }
        if at < left || column > left + usize::from(area.width) || cell.width == 0 {
            continue;
        }
        let x = area.x + (at - left) as u16;
        let selected_cell = !selected.is_empty()
            && selected.start < cell.raw_char_end
            && cell.raw_char_start < selected.end;
        let mut style = if selected_cell {
            let mut selected_style = cell.style;
            if cell.raw_char_start == cell.raw_char_end {
                selected_style.bg = page.and_then(|s| s.bg);
            }
            selected_style.patch(theme.selection())
        } else {
            cell.style
        };
        // A tab's expanded spaces occupy separate terminal cells.
        let symbol =
            if cell.grapheme.starts_with(' ') || cell.grapheme.chars().any(char::is_control) {
                " "
            } else {
                &cell.grapheme
            };
        let marker = marks.and_then(|m| m.cell(cell));
        if let Some(base) = page
            && !selected_cell
        {
            // Preserve explicit search/diagnostic fills, never reset the sheet
            // to the terminal background for plain syntax runs.
            if style.bg.is_none() || style.bg == Some(ratatui_core::style::Color::Reset) {
                style.bg = base.bg;
            }
            // Crossterm sends BOTH colours on every fg transition. A blank
            // with no visible ink can continue the preceding colour run.
            if symbol == " "
                && marker.is_none()
                && style.add_modifier.is_empty()
                && style.bg == base.bg
            {
                style.fg = if x > area.x {
                    Some(buf[(x - 1, area.y)].fg)
                } else {
                    base.fg
                };
            }
        }
        buf[(x, area.y)].set_symbol(symbol).set_style(style);
        for dx in 1..cell.width {
            buf[(x + dx, area.y)].set_symbol(" ").set_style(style);
        }
        if let Some((glyph, mark)) = marker {
            for (i, c) in glyph.text.chars().take(cell.width.into()).enumerate() {
                let target = &mut buf[(x + i as u16, area.y)];
                target.set_char(c);
                if !selected_cell {
                    target.set_style(mark);
                }
            }
        }
    }
}

fn text_rect(w: &TextEditorWidget, area: Rect, theme: &Theme) -> Rect {
    let status = w.show_status_bar && area.height >= 2;
    let height = area.height - u16::from(status);
    let right = if w.show_right_margin {
        w.right_margin.width(theme).min(area.width)
    } else {
        0
    };
    let gutter = if w.show_gutter {
        w.gutter_width(theme).min(area.width - right)
    } else {
        0
    };
    let pad = w.page.sheet.unwrap_or(0).min(area.width - right - gutter);
    Rect::new(
        area.x + gutter,
        area.y,
        area.width - right - gutter - pad,
        height,
    )
}

pub(super) fn active_ranges(w: &TextEditorWidget, index: usize) -> SmallVec<[Range<usize>; 2]> {
    let start = w.doc.line_to_char(index);
    let end = w.doc.line_col_to_char(index, usize::MAX);
    let mut active = SmallVec::<[Range<usize>; 2]>::new();
    if w.reveal_policy == RevealPolicy::Cursor {
        for s in w.selections.iter() {
            if s.start() < end && s.end() > start && !s.is_empty() {
                active.push(s.start().max(start) - start..s.end().min(end) - start);
            }
            if (start..=end).contains(&s.head) {
                let p = s.head - start;
                active.push(p..p);
            }
        }
    }
    active
}

impl TextEditorWidget {
    pub(crate) fn hit_test(
        &mut self,
        area: Rect,
        x: u16,
        y: u16,
        theme: &Theme,
    ) -> Option<EditorPosition> {
        let text = text_rect(self, area, theme);
        if !text.contains((x, y).into()) {
            return None;
        }
        let mut target = usize::from(y - text.y);
        let mut skip = self.scroll_subrow();
        let mut vrow = self.scroll_top;
        let total = self.doc.len_lines();
        loop {
            let row = self.projection.row_at(total, vrow)?;
            vrow = vrow.checked_add(1)?;
            let VirtualRow::DocLine(line) = row else {
                skip = 0;
                if target == 0 && matches!(row, VirtualRow::BlockRow { .. }) {
                    return Some(EditorPosition {
                        line: self.projection.nearest_doc_line(total, vrow - 1)?,
                        col: 0,
                        scroll_top: self.scroll_top,
                        view_mode: 0,
                    });
                }
                target = target.checked_sub(1)?;
                continue;
            };
            if line >= total {
                return None;
            }
            let active = active_ranges(self, line);
            let spans = self.decorations.collect_line(self.doc.rope(), line, theme);
            let layout = self.layout_cache.get_or_layout(
                self.doc.rope(),
                line,
                &spans,
                self.reveal_policy,
                &active,
                self.wrap_mode,
                text.width,
                self.tab_width,
                theme.text(),
            );

            let first = std::mem::take(&mut skip);
            let visible = layout.rows.len().saturating_sub(first);
            if target < visible {
                let left = if self.wrap_mode == WrapMode::None {
                    self.scroll_left
                } else {
                    0
                };
                let col = layout.visual_to_raw(first + target, left.saturating_add(x - text.x));
                let col = self.doc.line_col_to_char(line, col) - self.doc.line_to_char(line);
                return Some(EditorPosition {
                    line,
                    col,
                    scroll_top: self.scroll_top,
                    view_mode: 0,
                });
            }
            target -= visible;
        }
    }
}

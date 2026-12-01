//! Buffer-only composer view. Model positions count characters; screen positions count cells.
use super::{CharacterLimitStatus, MarkdownEditor, PreviewMode};
use crate::commands::tree::tui::{
    theme::Theme,
    ui::markdown_highlight::{highlight_source, next_fence, render_markdown},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
};

/// The editorial measure applies separately to the source and preview panes.
fn column(area: Rect) -> Rect {
    let margin = u16::from(area.width >= 52) * 2;
    let width = area.width.saturating_sub(2 * margin).min(76);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y,
        width,
        area.height,
    )
}

impl MarkdownEditor {
    /// Update the viewport before interpreting page motion or preview-mode keys.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let area = area.intersection(buf.area);
        let footer_rows = if area.width < 94 { 2 } else { 1 };
        let height = area.height.saturating_sub(1 + footer_rows);
        self.set_viewport(area.width, height);
        if area.is_empty() {
            return;
        }
        buf.set_style(area, theme.panel());
        let body = Rect::new(area.x, area.y + 1, area.width, height);
        let mode = match self.mode {
            PreviewMode::Edit => self.lang.tr("Edit", "Правка"),
            PreviewMode::Split => self.lang.tr("Split preview", "Правка и просмотр"),
            PreviewMode::Preview => self.lang.tr("Preview", "Просмотр"),
        };
        let header = Rect::new(area.x, area.y, area.width, 1);
        buf.set_style(header, theme.surface());
        let toolbar = Line::from(vec![
            Span::styled(format!(" [{mode}] "), theme.title()),
            Span::styled(format!("{}  ", self.title), theme.text()),
            Span::styled(
                self.lang.tr(
                    "Ctrl+B bold · Ctrl+I italic · Ctrl+K code · F3/Ctrl+P preview",
                    "Ctrl+B жирный · Ctrl+I курсив · Ctrl+K код · F3/Ctrl+P просмотр",
                ),
                theme.surface_muted(),
            ),
        ]);
        buf.set_line(header.x, header.y, &toolbar, header.width);
        match self.mode {
            PreviewMode::Edit => self.draw_source(body, buf, theme),
            PreviewMode::Preview => self.draw_preview(body, buf, theme),
            PreviewMode::Split => {
                let left = body.width / 2;
                self.draw_source(Rect::new(body.x, body.y, left, body.height), buf, theme);
                self.draw_preview(
                    Rect::new(body.x + left, body.y, body.width - left, body.height),
                    buf,
                    theme,
                );
            }
        }
        if area.height > 1 {
            self.draw_status(
                Rect::new(
                    area.x,
                    body.bottom(),
                    area.width,
                    area.bottom() - body.bottom(),
                ),
                buf,
                theme,
            );
        }
    }

    fn draw_source(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let col = column(area);
        if col.is_empty() {
            return;
        }
        buf.set_style(col, theme.surface());
        if col.x > area.x {
            for y in col.y..col.bottom() {
                buf.set_stringn(col.x - 1, y, "│", 1, theme.editor_gutter());
            }
        }
        let mut fenced = self
            .lines
            .iter()
            .take(self.scroll_row)
            .fold(None, |state, line| next_fence(state, line));
        for (dy, (row, text)) in self
            .lines
            .iter()
            .enumerate()
            .skip(self.scroll_row)
            .take(col.height as usize)
            .enumerate()
        {
            let y = col.y + dy as u16;
            let source = highlight_source(text, fenced.is_some(), theme);
            fenced = next_fence(fenced, text);
            let cursor = (row == self.cursor_row).then(|| {
                let byte = text
                    .char_indices()
                    .nth(self.cursor_col)
                    .map_or(text.len(), |(i, _)| i);
                Span::raw(&text[..byte]).width()
            });
            let offset = cursor.unwrap_or(0).saturating_sub(col.width as usize - 1);
            let mut cells = 0;
            for g in source.styled_graphemes(theme.surface()) {
                let width = Span::raw(g.symbol).width();
                let at = cells;
                cells += width;
                if at < offset || width == 0 {
                    continue;
                }
                let x = at - offset;
                if x + width > col.width as usize {
                    break;
                }
                buf.set_stringn(col.x + x as u16, y, g.symbol, width, g.style);
            }
            if let Some(at) = cursor {
                let x = col.x + (at - offset) as u16;
                buf[(x, y)].set_style(theme.selection().add_modifier(Modifier::REVERSED));
            }
        }
    }

    fn draw_preview(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let col = column(area);
        if col.is_empty() {
            return;
        }
        buf.set_style(col, theme.surface());
        let lines = render_markdown(&self.value(), col.width, theme);
        let pos = if self.mode == PreviewMode::Split {
            self.scroll_row
        } else {
            self.preview_scroll
        };
        let start = pos.min(lines.len().saturating_sub(col.height as usize));
        if self.mode == PreviewMode::Preview {
            self.preview_scroll = start;
        }
        for (i, line) in lines
            .iter()
            .skip(start)
            .take(col.height as usize)
            .enumerate()
        {
            buf.set_line(col.x, col.y + i as u16, line, col.width);
        }
    }

    fn draw_status(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        buf.set_style(area, theme.status_bar());
        let chars = self.char_count();
        let words = self.word_count();
        let mut spans = vec![Span::styled(
            format!(
                " {} {}, {} {} · {} {} · ",
                self.lang.tr("Ln", "Стр."),
                self.cursor_row + 1,
                self.lang.tr("Col", "Стлб."),
                self.cursor_col + 1,
                words,
                self.lang.tr("words", "слов")
            ),
            theme.status_value(),
        )];
        spans.push(match self.char_limit {
            Some(max) => Span::styled(
                format!("{chars} / {max}"),
                meter(self.limit_status(), theme),
            ),
            None => Span::styled(
                format!("{} {}", chars, self.lang.tr("chars", "зн.")),
                theme.dim(),
            ),
        });
        let hint = Span::styled(
            self.lang.tr(
                " Ctrl+S Accept · Esc Cancel",
                " Ctrl+S Принять · Esc Отмена",
            ),
            theme.key_desc(),
        );
        if area.height == 1 {
            spans.push(hint);
        } else {
            buf.set_line(area.x, area.y + 1, &Line::from(hint), area.width);
        }
        buf.set_line(area.x, area.y, &Line::from(spans), area.width);
    }
}

fn meter(status: CharacterLimitStatus, theme: &Theme) -> Style {
    match status {
        CharacterLimitStatus::Exceeded => theme.danger(),
        CharacterLimitStatus::Warning => theme.warning(),
        CharacterLimitStatus::Normal => theme.dim(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tg_i18n::UiLang;
    #[test]
    fn editorial_measure_centers_and_shrinks() {
        for (w, expected) in [(0, 0), (26, 26), (52, 48), (60, 56), (100, 76), (220, 76)] {
            let col = column(Rect::new(4, 3, w, 10));
            assert_eq!(col.width, expected);
            assert_eq!(col.x, 4 + (w - expected) / 2);
        }
    }
    #[test]
    fn meter_thresholds_and_cursor_use_display_cells() {
        let theme = Theme::default();
        assert_eq!(meter(CharacterLimitStatus::Normal, &theme), theme.dim());
        assert_eq!(
            meter(CharacterLimitStatus::Warning, &theme),
            theme.warning()
        );
        assert_eq!(
            meter(CharacterLimitStatus::Exceeded, &theme),
            theme.danger()
        );
        let mut ed = MarkdownEditor::new("界я", "Title", UiLang::En).with_char_limit(Some(4));
        ed.cursor_col = 2;
        let area = Rect::new(0, 0, 100, 10);
        let mut buf = Buffer::empty(area);
        ed.render(area, &mut buf, &theme);
        assert!(
            buf[(column(area).x + 3, 1)]
                .modifier
                .contains(Modifier::REVERSED)
        );
        let footer: String = (0..area.width).map(|x| buf[(x, 9)].symbol()).collect();
        assert!(footer.contains("2 / 4"));
        assert!(footer.contains("Ctrl+S Accept"));
    }
}

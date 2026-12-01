//! Composer chrome: keep the writing measure independent of the embedding screen.
use super::{MarkdownEditor, PreviewMode, body};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
use vibe_registry::spot::markdown::TelegramIssueKind;

fn column(area: Rect) -> Rect {
    // Leave margins when possible, never sacrifice the last 56 usable columns.
    let width = area.width.saturating_sub(4).clamp(56, 78).min(area.width);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y,
        width,
        area.height,
    )
}

impl MarkdownEditor {
    pub fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let header_rows = if area.height >= 10 { 2 } else { 1 };
        let footer_rows = area
            .height
            .saturating_sub(header_rows)
            .min(if area.height >= 8 { 2 } else { 1 });
        let body_height = area.height.saturating_sub(header_rows + footer_rows);
        self.set_viewport(area.width, body_height);
        buf.set_style(area, theme.panel());
        let header = Rect::new(area.x, area.y, area.width, header_rows);
        self.toolbar(header, buf, theme);
        let sheet = column(Rect::new(
            area.x,
            area.y + header_rows,
            area.width,
            body_height,
        ));
        buf.set_style(sheet, theme.surface());
        if sheet.x > area.x {
            for y in sheet.y..sheet.bottom() {
                buf.set_stringn(sheet.x - 1, y, "│", 1, theme.editor_gutter());
            }
        }
        if !sheet.is_empty() {
            body::draw(self, sheet, buf, theme);
        }
        if footer_rows > 0 {
            self.status(
                Rect::new(area.x, sheet.bottom(), area.width, footer_rows),
                buf,
                theme,
            );
        }
    }

    fn toolbar(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let l = self.lang;
        let mode = match self.mode {
            PreviewMode::Live => l.tr("Live Preview", "Живой просмотр"),
            PreviewMode::Source => l.tr("Source", "Исходник"),
            PreviewMode::Reading => l.tr("Reading", "Чтение"),
        };
        let tg = self.telegram_mode();
        buf.set_style(area, theme.surface());
        let bar = Line::from(vec![
            Span::styled(
                if tg { "[✓] Telegram" } else { "[ ] Telegram" },
                if tg { theme.success() } else { theme.dim() },
            ),
            Span::styled(format!("  {mode}  "), theme.title()),
            Span::styled(&self.title, theme.text()),
        ]);
        buf.set_line(area.x, area.y, &bar, area.width);
        if area.height > 1 {
            let tools = Line::from(vec![
                Span::styled("Ctrl+T Telegram · F3 ", theme.key()),
                Span::styled(l.tr("view", "вид"), theme.key_desc()),
                Span::styled("   B I U S || ` > >! ↗  ", theme.accent()),
                Span::styled(
                    l.tr("H1–H6 · Table · Image", "H1–H6 · Таблица · Изображение"),
                    if tg {
                        theme.surface_muted()
                    } else {
                        theme.text()
                    },
                ),
            ]);
            buf.set_line(area.x, area.y + 1, &tools, area.width);
        }
    }

    fn status(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        buf.set_style(area, theme.status_bar());
        let l = self.lang;
        let mut spans = Vec::new();
        let mut hint = None;
        if let Some(report) = self.diagnostics.as_ref().filter(|_| self.telegram_mode()) {
            spans.push(Span::styled(
                format!("UTF-16: {} / {}", report.rendered_utf16, report.limit_utf16),
                tg_meter(report.rendered_utf16, theme),
            ));
            if !report.issues.is_empty() {
                spans.push(Span::styled(
                    format!(
                        "  ⚠ {} {}",
                        report.issues.len(),
                        l.tr("non-TG", "не для TG")
                    ),
                    theme.warning(),
                ));
                hint = report
                    .issues
                    .iter()
                    .find(|i| i.line == self.cursor_row + 1)
                    .map(|i| explain(&i.kind, l));
            }
        } else {
            spans.push(Span::styled(
                format!(
                    "{} {} · {} {} · {} {}",
                    self.lines.len(),
                    l.tr("lines", "стр."),
                    self.word_count(),
                    l.tr("words", "слов"),
                    self.char_count(),
                    l.tr("chars", "зн.")
                ),
                theme.status_value(),
            ));
            if let Some(limit) = self.char_limit {
                spans.push(Span::styled(format!(" / {limit}"), theme.dim()));
            }
        }
        spans.push(Span::styled(
            format!(
                "   {} {}, {} {}",
                l.tr("Ln", "Стр."),
                self.cursor_row + 1,
                l.tr("Col", "Стлб."),
                self.cursor_col + 1
            ),
            theme.status_value(),
        ));
        buf.set_line(area.x, area.y, &Line::from(spans), area.width);
        if area.height > 1 {
            let text =
                hint.unwrap_or(l.tr("Ctrl+S Accept · Esc Cancel", "Ctrl+S Принять · Esc Отмена"));
            buf.set_stringn(
                area.x,
                area.y + 1,
                text,
                area.width as usize,
                if hint.is_some() {
                    theme.warning()
                } else {
                    theme.key_desc()
                },
            );
        }
    }
}
fn tg_meter(n: usize, t: &Theme) -> Style {
    if n > 1024 {
        t.danger()
    } else if n >= 870 {
        t.warning()
    } else {
        t.dim()
    }
}
fn explain(kind: &TelegramIssueKind, l: UiLang) -> &'static str {
    use TelegramIssueKind::*;
    match kind {
        InlineImage => l.tr(
            "Inline images are not supported in captions; attach a cover instead.",
            "В подписи нет встроенных изображений; приложите обложку.",
        ),
        Table => l.tr(
            "Tables are sent as plain text.",
            "Таблица будет отправлена обычным текстом.",
        ),
        HorizontalRule => l.tr(
            "Horizontal rules are sent as text.",
            "Разделитель будет отправлен текстом.",
        ),
        HtmlTag => l.tr(
            "HTML tags are not interpreted in captions.",
            "HTML-теги в подписи не интерпретируются.",
        ),
        HeadingFlattened => l.tr(
            "Headings render as bold in Telegram.",
            "Заголовок в Telegram станет полужирным.",
        ),
        UnsafeUrl => l.tr(
            "This URL is not safe for a Telegram link.",
            "Этот адрес небезопасен для ссылки в Telegram.",
        ),
        CaptionTooLong => l.tr(
            "Shorten the caption to 1024 UTF-16 units.",
            "Сократите подпись до 1024 единиц UTF-16.",
        ),
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod integration_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editorial_measure_centers_and_shrinks() {
        for (w, expected) in [(0, 0), (26, 26), (52, 52), (60, 56), (100, 78), (220, 78)] {
            let col = column(Rect::new(4, 3, w, 10));
            assert_eq!(col.width, expected);
            assert_eq!(col.x, 4 + (w - expected) / 2);
        }
    }
    #[test]
    fn telegram_uses_native_utf16_thresholds() {
        let t = Theme::default();
        assert_eq!(tg_meter(869, &t), t.dim());
        assert_eq!(tg_meter(870, &t), t.warning());
        assert_eq!(tg_meter(1024, &t), t.warning());
        assert_eq!(tg_meter(1025, &t), t.danger());
    }
}

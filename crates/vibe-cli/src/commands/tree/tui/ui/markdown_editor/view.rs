//! Composer chrome: keep the writing measure independent of the embedding screen.
#![deny(unsafe_code)]
use super::super::editor::{SearchBarView, render_search_bar};
use super::{EditorWidthMode, MarkdownEditor, PreviewMode, body};
#[path = "split.rs"]
mod split;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::widgets::Widget;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use ratatui_widgets::clear::Clear;
use vibe_registry::spot::markdown::TelegramIssueKind;

fn column(area: Rect, mode: EditorWidthMode, column_width: u16) -> Rect {
    // Leave margins when possible, never sacrifice the last 56 usable columns.
    let width = match mode {
        EditorWidthMode::CenteredColumn => area
            .width
            .saturating_sub(4)
            .max(area.width.min(40))
            .min(column_width.clamp(40, 160)),
        EditorWidthMode::FitToScreen => area.width,
    };
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y,
        width,
        area.height,
    )
}

impl MarkdownEditor {
    pub fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_with_keymap(area, buf, theme, None);
    }
    pub(crate) fn render_with_keymap(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        map: Option<&vibe_actions::Keymap>,
    ) {
        self.last_layout_lines = 0;
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        Clear.render(area, buf);
        self.mouse_cells.clear();
        self.mouse_keys.clear();
        let measure = column(area, self.width_mode, self.column_width);
        let header_rows = if area.height >= 10 { 2 } else { 1 };
        let footer_rows = area.height.saturating_sub(header_rows).min(
            if area.height >= 10
                && self.telegram_mode()
                && self
                    .metrics
                    .issue_index_on_line(self.cursor_row + 1)
                    .is_some()
            {
                3
            } else if area.height >= 8 {
                2
            } else {
                1
            },
        );
        let body_height = area.height.saturating_sub(header_rows + footer_rows);

        let search_rows = u16::from(self.search.open && body_height > 1);
        buf.set_style(area, theme.panel());
        let header = Rect::new(measure.x, area.y, measure.width, header_rows);
        self.toolbar(header, buf, theme);
        let sheet = column(
            Rect::new(
                area.x,
                area.y + header_rows,
                area.width,
                body_height - search_rows,
            ),
            self.width_mode,
            self.column_width,
        );
        buf.set_style(sheet, theme.surface());
        split::draw(self, sheet, buf, theme);
        if search_rows > 0 {
            let editable = self.mode != PreviewMode::Reading;
            render_search_bar(
                Rect::new(sheet.x, sheet.bottom(), sheet.width, 1),
                buf,
                theme,
                self.lang,
                SearchBarView {
                    query: &self.search.query,
                    replace: editable
                        .then_some(self.search.replacement.as_deref())
                        .flatten(),
                    focus_replace: editable && self.search.editing,
                    current: (self.search.total > 0).then_some(self.search.index),
                    total: self.search.total,
                },
            );
        }
        if footer_rows > 0 {
            self.status(
                Rect::new(
                    sheet.x,
                    sheet.bottom() + search_rows,
                    sheet.width,
                    footer_rows,
                ),
                buf,
                theme,
                map,
            );
        }
        self.draw_overlay(area, buf, theme, map);
    }

    fn toolbar(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let l = self.lang;
        let mode = match self.mode {
            PreviewMode::Split => l.tr("Mode", "Вид"),
            PreviewMode::Live => l.tr("Live", "Живой"),
            PreviewMode::Source => l.tr("Source", "Исходник"),
            PreviewMode::Reading => l.tr("Read", "Чтение"),
        };
        Clear.render(area, buf);
        buf.set_style(area, theme.surface());
        let arrow = if theme.tier().uses_ascii_frames() {
            "="
        } else {
            "↔"
        };
        let width = match self.width_mode {
            EditorWidthMode::CenteredColumn => {
                format!("[{arrow} {} {}]", l.tr("Col", "Колонка"), self.column_width)
            }
            EditorWidthMode::FitToScreen => format!("[{arrow} {}]", l.tr("Fit", "По ширине")),
        };
        let chips = [
            (format!("[{mode}]"), KeyCode::F(3), KeyModifiers::NONE),
            (
                l.tr("[Split]", "[Сплит]").into(),
                KeyCode::F(4),
                KeyModifiers::NONE,
            ),
            (
                if self.telegram_mode() {
                    if theme.tier().uses_ascii_frames() {
                        "[x] Telegram"
                    } else {
                        "[✓] Telegram"
                    }
                } else {
                    "[ ] Telegram"
                }
                .into(),
                KeyCode::Char('t'),
                KeyModifiers::ALT,
            ),
            (width, KeyCode::Char('z'), KeyModifiers::ALT),
            ("-".into(), KeyCode::Char('['), KeyModifiers::ALT),
            ("+".into(), KeyCode::Char(']'), KeyModifiers::ALT),
            (
                l.tr("[Save]", "[Принять]").into(),
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            ),
            (
                l.tr("[Close]", "[Закрыть]").into(),
                KeyCode::Esc,
                KeyModifiers::NONE,
            ),
        ];
        self.chip_row(area, &chips, buf, theme);
        if area.height > 1 {
            let tools: Vec<_> = [
                ("B", 'b', KeyModifiers::CONTROL),
                ("I", 'i', KeyModifiers::CONTROL),
                ("U", 'u', KeyModifiers::CONTROL),
                ("S", 's', KeyModifiers::ALT),
                ("||", 'o', KeyModifiers::ALT),
                ("Code", 'c', KeyModifiers::ALT),
                ("H1", '1', KeyModifiers::ALT),
                ("H2", '2', KeyModifiers::ALT),
                ("H3", '3', KeyModifiers::ALT),
                ("Quote", 'q', KeyModifiers::ALT),
                ("Link", 'k', KeyModifiers::CONTROL),
                ("Image", 'g', KeyModifiers::ALT),
            ]
            .into_iter()
            .map(|(label, c, m)| (label.into(), KeyCode::Char(c), m))
            .collect();
            self.chip_row(
                Rect::new(area.x, area.y + 1, area.width, 1),
                &tools,
                buf,
                theme,
            );
        }
    }

    fn chip_row(
        &mut self,
        area: Rect,
        chips: &[(String, KeyCode, KeyModifiers)],
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        let mut x = area.x;
        for (label, code, modifiers) in chips {
            if x >= area.right() {
                break;
            }
            x += self.chip(
                Rect::new(x, area.y, area.right() - x, 1),
                label,
                *code,
                *modifiers,
                buf,
                theme,
            ) + 1;
        }
    }

    fn status(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        map: Option<&vibe_actions::Keymap>,
    ) {
        Clear.render(area, buf);
        buf.set_style(area, theme.status_bar());
        let l = self.lang;
        let sep = if theme.tier().uses_ascii_frames() {
            "|"
        } else {
            "·"
        };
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
                        "  {} {} {}",
                        if theme.tier().uses_ascii_frames() {
                            "!"
                        } else {
                            "⚠"
                        },
                        report.issues.len(),
                        l.tr("non-TG", "не для TG")
                    ),
                    theme.warning(),
                ));
                hint = self
                    .metrics
                    .issue_index_on_line(self.cursor_row + 1)
                    .and_then(|index| report.issues.get(index))
                    .map(|i| explain(&i.kind, l));
            }
        } else {
            spans.push(Span::styled(
                format!(
                    "{} {} {sep} {} {} {sep} {} {}",
                    self.line_count(),
                    l.tr("lines", "стр."),
                    self.metrics.word_count(),
                    l.tr("words", "слов"),
                    self.metrics.char_count(&self.doc),
                    l.tr("chars", "зн.")
                ),
                theme.status_value(),
            ));
            if let Some(limit) = self.char_limit {
                spans.push(Span::styled(format!(" / {limit}"), theme.dim()));
            }
        }
        spans.push(Span::styled(format!(" {sep} {}", self.title), theme.dim()));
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
        if let Some(text) = hint
            && area.height > 2
        {
            buf.set_stringn(
                area.x,
                area.y + 1,
                text,
                area.width as usize,
                theme.warning(),
            );
        }
        buf.set_line(area.x, area.y, &Line::from(spans), area.width);
        if area.height > 1 {
            let y = area.bottom() - 1;
            let mut x = area.x;
            for (id, n, label) in [
                ("save", 2, l.tr("[Save]", "[Принять]")),
                ("view", 3, l.tr("[Mode]", "[Вид]")),
                ("split", 4, l.tr("[Split]", "[Сплит]")),
                ("find", 7, l.tr("[Find]", "[Найти]")),
                ("menu", 9, l.tr("[Actions]", "[Действия]")),
                ("close", 10, l.tr("[Close]", "[Закрыть]")),
            ] {
                let digits =
                    map.map_or_else(|| n.to_string(), |map| super::menu::shortcut(map, id));
                let key_width = Span::raw(&digits).width();
                let size = key_width + Span::raw(label).width();
                if size > usize::from(area.right() - x) {
                    break;
                }
                buf.set_string(x, y, &digits, theme.key_desc());
                buf.set_string(x + key_width as u16, y, label, theme.selection());
                self.mouse_keys.push((
                    Rect::new(x, y, size as u16, 1),
                    super::KeyEvent::new(KeyCode::F(n), KeyModifiers::NONE),
                ));
                x += size as u16;
                if x == area.right() {
                    break;
                }
                x += 1;
            }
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
        for (w, expected) in [(0, 0), (26, 26), (52, 48), (60, 56), (100, 78), (220, 78)] {
            let col = column(Rect::new(4, 3, w, 10), EditorWidthMode::CenteredColumn, 78);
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

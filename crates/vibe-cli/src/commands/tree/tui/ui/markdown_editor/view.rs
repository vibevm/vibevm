#![deny(unsafe_code)]
//! Composer chrome: keep the writing measure independent of the embedding screen.
use super::super::editor::{SearchBarView, render_search_bar};
use super::{EditorWidthMode, MarkdownEditor, PreviewMode, body};
#[path = "split.rs"]
mod split;
use super::super::system::{hint_bar::McKeyBar, style::SystemStyle};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use vibe_registry::spot::markdown::TelegramIssueKind;

impl UiLang {
    pub(crate) fn editor_location(self, line: usize, col: usize) -> String {
        format!(
            "{} {line}, {} {col}",
            self.tr("Ln", "Стр."),
            self.tr("Col", "Кол.")
        )
    }
    pub(crate) fn line_unit(self, n: usize) -> &'static str {
        if matches!(self, UiLang::En) {
            return if n == 1 { "line" } else { "lines" };
        }
        match (n % 100, n % 10) {
            (11..=14, _) => "строк",
            (_, 1) => "строка",
            (_, 2..=4) => "строки",
            _ => "строк",
        }
    }
}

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
        self.transfer.buttons.clear();
        self.mouse_cells.clear();
        self.mouse_keys.clear();
        if self.is_page_mode() {
            self.render_page(area, buf, theme, map);
            return;
        }
        let measure = column(area, self.width_mode, self.column_width);
        let header_rows = if self.zen {
            0
        } else if area.height >= 10 {
            2
        } else {
            1
        };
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
        let footer_rows = if self.zen { 0 } else { footer_rows };
        let body_height = area.height.saturating_sub(header_rows + footer_rows);

        let search_rows = u16::from(self.search.open && body_height > 1);
        let base = SystemStyle(theme).base();
        for p in area.positions() {
            buf[p].reset();
            buf[p].set_style(base);
        }
        let header = Rect::new(measure.x, area.y, measure.width, header_rows);
        if !self.zen {
            self.toolbar(header, buf, theme);
        }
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
        if self.zen {
            body::draw(self, sheet, buf, theme);
        } else {
            split::draw(self, sheet, buf, theme);
        }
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

    pub(super) fn toolbar(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let l = self.lang;
        let mode = match self.mode {
            PreviewMode::Split => l.tr("Mode", "Режим"),
            PreviewMode::Live => l.tr("Live", "Живой"),
            PreviewMode::Source => l.tr("Source", "Исходник"),
            PreviewMode::Reading => l.tr("Read", "Чтение"),
        };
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
                l.tr("[Split]", "[Рядом]").into(),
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
            (width, KeyCode::Char('u'), KeyModifiers::ALT),
            ("-".into(), KeyCode::Char('['), KeyModifiers::ALT),
            ("+".into(), KeyCode::Char(']'), KeyModifiers::ALT),
        ];
        self.chip_row(area, &chips, buf, theme);
        if area.height > 1 {
            let tools: Vec<_> = [
                (l.tr("B", "Ж"), 'b', KeyModifiers::CONTROL),
                (l.tr("I", "К"), 'i', KeyModifiers::CONTROL),
                (l.tr("U", "Ч"), 'u', KeyModifiers::CONTROL),
                (l.tr("S", "З"), 's', KeyModifiers::ALT),
                ("||", 'o', KeyModifiers::ALT),
                (l.tr("Code", "Код"), 'c', KeyModifiers::ALT),
                ("H1", '1', KeyModifiers::ALT),
                ("H2", '2', KeyModifiers::ALT),
                ("H3", '3', KeyModifiers::ALT),
                (l.tr("Quote", "Цитата"), 'q', KeyModifiers::ALT),
                (l.tr("Link", "Ссылка"), 'k', KeyModifiers::CONTROL),
                (l.tr("Image", "Изображение"), 'g', KeyModifiers::ALT),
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
            if Span::raw(label).width() > usize::from(area.right().saturating_sub(x)) {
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

    pub(super) fn status(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        map: Option<&vibe_actions::Keymap>,
    ) {
        buf.set_style(area, theme.status_bar());
        let l = self.lang;
        let sep = if theme.tier().uses_ascii_frames() {
            "|"
        } else {
            "·"
        };
        let mut spans = Vec::new();
        let mut hint = None;
        if self.transfer.copied.is_some() {
            spans.push(Span::styled(l.tr("Copied  ", "Скопировано  "), theme.dim()));
        }
        if self.mode == PreviewMode::Reading && self.selection().is_some() {
            spans.push(Span::styled(
                l.tr(
                    "D Pocket | W Quote | C Copy  ",
                    "В в Карман | Ц цитировать | С копировать  ",
                ),
                theme.dim(),
            ));
        }
        if let Some(message) = self.page.message {
            spans.push(Span::styled(format!("{message}  "), theme.dim()));
        }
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
                    l.line_unit(self.line_count()),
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
        let position = Span::styled(
            format!(
                "   {}",
                l.editor_location(self.cursor_row + 1, self.cursor_col + 1)
            ),
            theme.status_value(),
        );
        let used = spans.iter().map(Span::width).sum::<usize>() + position.width() + 3;
        let room = usize::from(area.width).saturating_sub(used);
        if room > 0 {
            let title = super::super::system::wrap::truncate_tail(&self.title, room, theme.tier());
            spans.push(Span::styled(format!(" {sep} {title}"), theme.dim()));
        }
        spans.push(position);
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
            let actions = [
                ("save", 2, l.tr("Save", "Сохранить"), l.tr("Save", "Сохр.")),
                ("view", 3, l.tr("Mode", "Режим"), l.tr("Mode", "Режим")),
                ("split", 4, l.tr("Split", "Рядом"), l.tr("Split", "Рядом")),
                ("find", 7, l.tr("Find", "Поиск"), l.tr("Find", "Поиск")),
                ("menu", 9, l.tr("Menu", "Меню"), l.tr("Menu", "Меню")),
                (
                    "close",
                    10,
                    l.tr("Close", "Закрыть"),
                    l.tr("Close", "Закрыть"),
                ),
            ];
            let slots = actions.map(|(id, n, long, short)| {
                let key = match map {
                    None => format!("F{n}"),
                    Some(_) if id == "menu" => "F9".into(),
                    Some(map) if id == "close" => {
                        let addr =
                            vibe_actions::ActionAddr::new("vibe.markdown.editor", id).unwrap();
                        map.bindings_for(&addr)
                            .into_iter()
                            .map(|b| vibe_actions::format_chord(&b.chord))
                            .filter(|k| k != "Esc")
                            .min_by_key(|k| k != "F10")
                            .unwrap_or_default()
                    }
                    Some(map) => super::menu::shortcut(map, id),
                };
                (key, long, short)
            });
            for hit in McKeyBar::paint(Rect::new(area.x, y, area.width, 1), &slots, theme, buf) {
                let n = actions[hit.original_index].1;
                self.mouse_keys.push((
                    Rect::new(hit.x, y, hit.width, 1),
                    super::KeyEvent::new(KeyCode::F(n), KeyModifiers::NONE),
                ));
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

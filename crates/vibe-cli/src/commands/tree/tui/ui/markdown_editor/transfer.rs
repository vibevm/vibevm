#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::clipboard;
use std::{
    ops::Range,
    time::{Duration, Instant},
};
#[derive(Default)]
pub(super) struct Transfer {
    pub copied: Option<Instant>,
    pub buttons: Vec<(ratatui_core::layout::Rect, Range<usize>)>,
    copied_block: Option<usize>,
    pending: Option<Paste>,
    quote: Option<(bool, String)>,
}
struct Paste {
    raw: String,
    offset: usize,
    text: String,
    range: Range<usize>,
    version: u64,
}
impl MarkdownEditor {
    pub(super) fn preview_button(
        &mut self,
        source: usize,
        area: ratatui_core::layout::Rect,
        buf: &mut ratatui_core::buffer::Buffer,
        theme: &crate::commands::tree::tui::theme::Theme,
    ) {
        let Some(block) = self.fences.block(source) else {
            return;
        };
        if block.end > self.line_count()
            || block.end <= block.start + 2
            || area.width < 18
            || self
                .transfer
                .buttons
                .last()
                .is_some_and(|(_, b)| b.start == block.start)
        {
            return;
        }
        let label = if self.transfer.copied.is_some_and(|t| t > Instant::now())
            && self.transfer.copied_block == Some(block.start)
        {
            self.lang.tr("[Copied]", "[Скопировано]")
        } else {
            self.lang.tr("[Copy]", "[Копировать]")
        };
        let width = label.chars().count() as u16;
        // Preserve frame corners, language tags and code even in clipped panes.
        let Some(x) = (area.x + 2..area.right() - width - 1).find(|&x| {
            (x..x + width).all(|dx| matches!(buf[(dx, area.y)].symbol(), " " | "─" | "-"))
        }) else {
            return;
        };
        let rect = ratatui_core::layout::Rect::new(x, area.y, width, 1);
        buf.set_stringn(rect.x, rect.y, label, width as usize, theme.dim());
        self.transfer.buttons.push((rect, block));
    }
    pub(super) fn copy_at(&mut self, point: ratatui_core::layout::Position) -> bool {
        self.copy_at_with(point, Self::copy_code)
    }
    fn copy_at_with(
        &mut self,
        point: ratatui_core::layout::Position,
        copy: impl FnOnce(&mut Self, String) -> bool,
    ) -> bool {
        let Some((_, block)) = self
            .transfer
            .buttons
            .iter()
            .find(|(r, _)| r.contains(point))
            .cloned()
        else {
            return false;
        };
        if self.fences.block(block.start) != Some(block.clone()) {
            return false;
        }
        let raw = self
            .doc
            .rope()
            .slice(self.doc.line_to_char(block.start + 1)..self.doc.line_to_char(block.end - 1))
            .to_string();
        let body = raw
            .strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix(['\n', '\r']))
            .unwrap_or(&raw);
        if copy(self, body.to_string()) {
            self.transfer.copied_block = Some(block.start);
        }
        true
    }
    pub(super) fn copy_code(&mut self, text: String) -> bool {
        self.copy_code_with(text, |text| clipboard::write(text).is_ok())
    }
    fn copy_code_with(&mut self, text: String, write: impl FnOnce(&str) -> bool) -> bool {
        self.transfer.copied_block = None;
        self.transfer.copied = None;
        self.clipboard = clipboard::lf(&text);
        if !write(&self.clipboard) {
            return false;
        }
        self.transfer.copied = Some(Instant::now() + Duration::from_millis(1500));
        true
    }
    fn preview_text(&self) -> Option<String> {
        let selection = self.selection()?;
        let start = selection.start.0;
        let end = selection.end.0;
        let text = self
            .doc
            .rope()
            .slice(
                self.doc.line_to_char(start)
                    ..self.doc.line_to_char((end + 1).min(self.line_count())),
            )
            .to_string();
        if text.trim().is_empty() {
            return None;
        }
        let path = if self.preview_path.is_empty() {
            &self.title
        } else {
            &self.preview_path
        };
        let lines = if start == end {
            (start + 1).to_string()
        } else {
            format!("{}-{}", start + 1, end + 1)
        };
        Some(format!(
            "{path}:{lines}\n{}",
            clipboard::fenced(text.strip_suffix('\n').unwrap_or(&text), "md")
        ))
    }
    fn preview_screen_text(&self) -> Option<String> {
        use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
        let selection = self.selection()?;
        if self.edit_range().is_empty() || self.line_count() == 0 {
            return None;
        }
        let tier = self.viewport_width.tier.unwrap_or(Tier::T3);
        let theme = Theme::new(PaletteName::MisanthropicDark, tier);
        let end_row = if selection.end.0 > selection.start.0 && selection.end.1 == 0 {
            selection.end.0 - 1
        } else {
            selection.end.0
        }
        .min(self.line_count() - 1);
        let mut lines = Vec::new();
        for row in selection.start.0..=end_row {
            let line = self.line_text(row);
            let len = line.chars().count();
            let col_start = if row == selection.start.0 {
                selection.start.1.min(len)
            } else {
                0
            };
            let col_end = if row == selection.end.0
                && (selection.end.0 == selection.start.0 || selection.end.1 > 0)
            {
                selection.end.1.min(len)
            } else {
                len
            };
            if let Some(block) = self.fences.block(row) {
                if row == block.start || row + 1 == block.end {
                    continue;
                }
                lines.push(
                    line.chars()
                        .skip(col_start)
                        .take(col_end.saturating_sub(col_start))
                        .collect(),
                );
                continue;
            }
            let projected = super::body::tokens::project(&line, None, false, &theme);
            let mut out = String::new();
            for (span, (base, literal)) in projected.spans.into_iter().zip(projected.origins) {
                if literal {
                    for (idx, ch) in span.content.chars().enumerate() {
                        if (col_start..col_end).contains(&(base + idx)) {
                            out.push(ch);
                        }
                    }
                } else if (col_start..col_end).contains(&base) {
                    out.push_str(&span.content);
                }
            }
            lines.push(out);
        }
        let joined = lines.join("\n");
        (!joined.trim().is_empty()).then_some(joined)
    }
    pub(crate) fn quote_preview(&mut self, pocket: bool) {
        if let Some(text) = self.preview_text() {
            self.transfer.quote = Some((pocket, text))
        }
    }
    pub(crate) fn take_preview_quote(&mut self) -> Option<(bool, String)> {
        self.transfer.quote.take()
    }
    pub(super) fn preview_key(&mut self, k: KeyEvent) -> bool {
        if self.mode != PreviewMode::Reading
            || !(k.modifiers - KeyModifiers::SHIFT).is_empty()
            || self.selection().is_none()
        {
            return false;
        }
        let shifted = k.modifiers.contains(KeyModifiers::SHIFT);
        match k.code {
            KeyCode::Char('d' | 'D' | 'в' | 'В') if !shifted => self.quote_preview(true),
            KeyCode::Char('w' | 'W' | 'ц' | 'Ц') if !shifted => self.quote_preview(false),
            KeyCode::Char('c' | 'C' | 'с' | 'С') => {
                let screen = shifted || matches!(k.code, KeyCode::Char('C' | 'С'));
                let text = if screen {
                    self.preview_screen_text()
                } else {
                    self.preview_text()
                };
                if let Some(text) = text {
                    self.clipboard = text.clone();
                    let _ = clipboard::write(&text);
                }
            }
            KeyCode::Esc if !shifted => self.selection_anchor = None,
            _ => return false,
        }
        true
    }
    pub(crate) fn paste_plain(&mut self, raw: &str) {
        if self.mode == PreviewMode::Reading || self.search.open {
            return;
        }
        self.cancel_paste();
        if raw.len() > clipboard::MAX_COPY_BYTES {
            self.page.message = Some(self.lang.tr("Paste too large", "Слишком большая вставка"));
            return;
        }
        self.transfer.pending = Some(Paste {
            raw: raw.to_owned(),
            text: String::with_capacity(raw.len()),
            offset: 0,
            version: self.doc.version(),
            range: self.edit_range(),
        });
        // Standalone hosts have no file-session tick. File-backed editors yield between batches.
        self.poll_transfer();
        if !self.file_session {
            while self.transfer.pending.is_some() {
                self.poll_transfer();
            }
        }
    }
    pub(crate) fn cancel_paste(&mut self) {
        if self.transfer.pending.take().is_some() {
            self.page.message = Some(self.lang.tr("Paste cancelled", "Вставка отменена"))
        }
    }
    pub(crate) fn transfer_pending(&self) -> bool {
        self.transfer.pending.is_some() || self.transfer.copied.is_some()
    }
    pub(crate) fn poll_transfer(&mut self) -> bool {
        let expired = self.transfer.copied.is_some_and(|t| t <= Instant::now());
        if expired {
            self.transfer.copied = None
        }
        if self.mode == PreviewMode::Reading {
            self.cancel_paste()
        }
        let Some(p) = self.transfer.pending.as_mut() else {
            return expired;
        };
        let Some(edits) = self.doc.splice_records_since(p.version) else {
            self.cancel_paste();
            return true;
        };
        for edit in edits {
            if edit.old_end_char <= p.range.start && edit.start_char < p.range.start {
                let shift = |i: usize| i - edit.old_end_char + edit.new_end_char;
                p.range = shift(p.range.start)..shift(p.range.end)
            } else if edit.start_char < p.range.end || edit.start_char == p.range.start {
                self.cancel_paste();
                return true;
            }
        }
        p.version = self.doc.version();
        let mut end = p
            .raw
            .floor_char_boundary((p.offset + 16384).min(p.raw.len()));
        if p.raw[..end].ends_with('\r') && p.raw[end..].starts_with('\n') {
            end -= 1
        }
        for c in p.raw[p.offset..end].replace("\r\n", "\n").chars() {
            match c {
                '\r' => p.text.push('\n'),
                '\n' | '\t' => p.text.push(c),
                c if !c.is_control() => p.text.push(c),
                _ => {}
            }
        }
        p.offset = end;
        if end == p.raw.len() {
            let p = self.transfer.pending.take().unwrap();
            if !p.text.is_empty() {
                let caret = p.range.start + p.text.chars().count();
                self.apply_doc_edit(p.range, &p.text);
                (self.cursor_row, self.cursor_col) = self.doc.line_col(caret);
                self.ensure_visible();
            }
        }
        true
    }
}
#[test]
fn chunked_single_undo() {
    let mut e = MarkdownEditor::new("abc", "test.md", UiLang::En);
    e.file_session = true;
    let text = "é界".repeat(15000);
    e.handle_paste(&text);
    assert!(e.transfer_pending());
    while e.transfer_pending() {
        e.poll_transfer();
    }
    assert!(e.value().starts_with(&text));
    e.undo();
    assert_eq!(e.value(), "abc");
}
#[test]
fn copy_block_normalizes_line_endings() {
    use ratatui_core::layout::{Position, Rect};
    for sep in ["\n", "\r\n", "\r"] {
        let block = ["```rust", "one", "two", "```", ""].join(sep);
        let mut e = MarkdownEditor::new(&block, "test.md", UiLang::En);
        e.transfer.buttons.push((Rect::new(0, 0, 1, 1), 0..4));
        assert!(
            e.copy_at_with(Position::new(0, 0), |e, text| e
                .copy_code_with(text, |s| s == "one\ntwo")),
            "{sep:?}"
        );
        assert_eq!(e.transfer.copied_block, Some(0));
        assert!(e.copy_at_with(Position::new(0, 0), |e, text| {
            e.copy_code_with(text, |_| false)
        }));
        assert_eq!(e.transfer.copied_block, None);
        assert_eq!(e.clipboard, "one\ntwo");
    }
}
#[test]
fn reading_quote() {
    let mut e = MarkdownEditor::new("A\nB\nC", "test.md", UiLang::En);
    e.set_mode(PreviewMode::Reading);
    e.selection_anchor = Some((0, 0));
    e.cursor_row = 1;
    e.cursor_col = 1;
    e.handle_key(KeyEvent::new(KeyCode::Char('ц'), KeyModifiers::NONE));
    assert_eq!(
        e.take_preview_quote(),
        Some((false, "test.md:1-2\n```md\nA\nB\n```".into()))
    );
}
#[test]
fn reading_selection_strip_and_shift_c_screen_copy() {
    use crate::commands::tree::tui::{
        settings::page_prefs::{PagePrefs, StatusBarMode},
        theme::{PaletteName, Theme, Tier},
        ui::editor_chrome::{
            glyphs::ChromeGlyphs,
            status_bar::{StatusBar, draw_status_bar},
        },
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};

    for (lang, expected, expected_t0) in [
        (
            UiLang::Ru,
            "В — в Карман · Ц — цитировать · С — копировать · Shift+С — как на экране",
            "В - в Карман - Ц - цитировать - С - копировать - Shift+С - как на экране",
        ),
        (
            UiLang::En,
            "d Pocket · w quote · c copy · Shift+C screen copy",
            "d Pocket - w quote - c copy - Shift+C screen copy",
        ),
    ] {
        let mut e = MarkdownEditor::new(
            "# Search\n\nCheck **retry** and [guide](https://example.org).",
            "guide.md",
            lang,
        );
        e.set_page(&PagePrefs::default(), None, None);
        e.set_mode(PreviewMode::Reading);
        assert!(
            !e.page_contribution()
                .status_segments()
                .iter()
                .any(|s| s.id == "reading.selection")
        );

        e.selection_anchor = Some((0, 0));
        e.cursor_row = 2;
        e.cursor_col = e.line_text(2).chars().count();

        let segments = e.page_contribution().status_segments();
        let seg = segments
            .iter()
            .find(|s| s.id == "reading.selection")
            .expect("missing reading.selection segment");
        assert_eq!(seg.label, expected);
        assert_eq!(
            e.reading_selection_strip(true).as_deref(),
            Some(expected_t0)
        );

        // Verify 120-column Tab-2 EditorShell StatusBar renders the full strip without clipping.
        let area = Rect::new(0, 0, 120, 1);
        let mut buf = Buffer::empty(area);
        let prefs = PagePrefs::default();
        draw_status_bar(
            area,
            &StatusBar {
                read_only: true,
                file_name: Some("guide.md".into()),
                dirty: false,
                ribbon_hidden: false,
                mode: StatusBarMode::Word,
                lang,
                glyphs: ChromeGlyphs::for_config(Tier::T3, prefs.shell.icons, false),
                line: 3,
                column: 19,
                heading: Some((1, 1)),
                words: 8,
                selected_words: Some(6),
                telegram: None,
                encoding: "UTF-8",
                eol: "LF",
                show_all: false,
                no_wrap: false,
                unlocked: false,
                width: 78,
                effective_width: 78,
                chrome_hint: None,
                transient_notice: None,
                char_under_caret: None,
            },
            e.page_contribution(),
            &Theme::new(PaletteName::RosePine, Tier::T3),
            &mut buf,
        );
        let rendered: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(rendered.contains(expected), "{rendered}");

        // Verify standalone T0 status rendering uses ASCII '-' separators.
        let mut standalone = MarkdownEditor::new("Check **retry**", "guide.md", lang);
        standalone.set_mode(PreviewMode::Reading);
        standalone.selection_anchor = Some((0, 0));
        standalone.cursor_col = 15;
        let full = Rect::new(0, 0, 120, 12);
        let mut t0_buf = Buffer::empty(full);
        standalone.render(
            full,
            &mut t0_buf,
            &Theme::new(PaletteName::RosePine, Tier::T0),
        );
        let t0_text: String = t0_buf.content.iter().map(|c| c.symbol()).collect();
        assert!(t0_text.contains(expected_t0), "{t0_text}");

        // Verify plain `c` copies fenced Markdown citation while `Shift+C`/`Shift+С` copies screen text.
        e.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(
            e.clipboard.starts_with("guide.md:1-3\n```md\n"),
            "{}",
            e.clipboard
        );

        for key in [
            KeyEvent::new(KeyCode::Char('C'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::Char('С'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::Char('с'), KeyModifiers::SHIFT),
        ] {
            e.clipboard.clear();
            e.handle_key(key);
            assert_eq!(e.clipboard, "Search\n\nCheck retry and guide.");
        }
    }
}

#[test]
fn failed_copy_clears_previous_confirmation() {
    let mut e = MarkdownEditor::new("", "test.md", UiLang::En);
    let start = Instant::now();
    assert!(e.copy_code_with("one".into(), |_| true));
    let expires = e.transfer.copied.unwrap();
    assert!(expires >= start + Duration::from_millis(1500));
    assert!(expires <= Instant::now() + Duration::from_millis(1500));
    e.transfer.copied_block = Some(3);
    assert!(!e.copy_code_with("two".into(), |_| false));
    assert!(e.transfer.copied.is_none() && e.transfer.copied_block.is_none());
}

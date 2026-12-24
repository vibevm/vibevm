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
fn windows_code(text: &str) -> String {
    if text.chars().take(262145).count() <= 262144 {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_owned()
    }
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
        self.copy_code(raw.strip_suffix('\n').unwrap_or(&raw).to_string());
        self.transfer.copied_block = Some(block.start);
        true
    }
    pub(super) fn copy_code(&mut self, text: String) {
        self.clipboard = text;
        let payload = if cfg!(windows) {
            windows_code(&self.clipboard)
        } else {
            self.clipboard.clone()
        };
        if clipboard::write(&payload).is_ok() {
            self.transfer.copied = Some(Instant::now() + Duration::from_millis(1500))
        }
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
            || !k.modifiers.is_empty()
            || self.selection().is_none()
        {
            return false;
        }
        match k.code {
            KeyCode::Char('d' | 'в' | 'В') => self.quote_preview(true),
            KeyCode::Char('w' | 'ц' | 'Ц') => self.quote_preview(false),
            KeyCode::Char('c' | 'с' | 'С') => {
                if let Some(text) = self.preview_text() {
                    let _ = clipboard::write(&text);
                }
            }
            KeyCode::Esc => self.selection_anchor = None,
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
    assert_eq!(windows_code("a\r\nb\nc"), "a\r\nb\r\nc");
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

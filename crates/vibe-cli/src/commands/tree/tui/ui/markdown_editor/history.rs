#![deny(unsafe_code)]
use super::{
    super::editor::{EditDelta, SelectionSet},
    DocumentMetrics, EditorSnapshot, MarkdownEditor, Pos,
};
use std::ops::Range;

// The document owns the text history. Navigation after an edit can change the
// location that redo should restore, so capture it at replay time.
#[derive(Clone, Debug)]
pub(super) struct Location {
    trailing: &'static str,
    caret: Pos,
    scroll: usize,
    rope: ropey::Rope,
    range: Range<usize>,
    inserted: usize,
}

impl MarkdownEditor {
    pub fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            lines: (0..self.line_count())
                .map(|row| self.line_text(row))
                .collect(),
            cursor_row: self.cursor_row,
            cursor_col: self.cursor_col,
            scroll_row: self.scroll_row,
        }
    }

    fn location(&self, range: Range<usize>, inserted: usize) -> Location {
        Location {
            trailing: self.trailing,
            caret: (self.cursor_row, self.cursor_col),
            scroll: self.scroll_row,
            rope: self.doc.rope().clone(),
            range,
            inserted,
        }
    }

    pub(super) fn offset(&self, (row, col): Pos) -> usize {
        self.doc.line_col_to_char(row, col)
    }

    pub(crate) fn apply_doc_edit(&mut self, range: Range<usize>, text: &str) {
        if self.doc.rope().slice(range.clone()) == text {
            self.begin_move(false);
            return;
        }
        let old_words = DocumentMetrics::count_lines_words(
            self.doc.rope(),
            self.doc.char_to_line(range.start)..=self.doc.char_to_line(range.end),
        );
        let before = self.location(range.clone(), text.chars().count());
        let caret = range.start + before.inserted;
        let delta = self.doc.replace_range(
            range,
            text,
            SelectionSet::point(self.offset(before.caret)),
            SelectionSet::point(caret),
            "Markdown",
        );
        self.redo.clear();
        if self.undo.len() == self.doc.undo_len() {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.finish_delta(delta, old_words);
    }

    fn finish_delta(&mut self, delta: EditDelta, old_words: usize) {
        self.transient_row = None;
        self.fences.update_delta(self.doc.rope(), delta);
        self.sync_fence_syntax(Some(delta));
        self.metrics.apply_delta(&self.doc, delta, old_words);
        if self
            .image_index
            .update_delta(self.doc.rope(), &self.fences, delta)
        {
            self.images
                .refresh_index(self.base_dir.as_deref(), &self.image_index);
        }
        self.begin_move(false);
        self.transfer.buttons.clear();
        self.mouse_cells.clear();
        self.mouse_scrolled = false;
        self.revision = self.revision.wrapping_add(1);
        // All caches belong to this revision, not the caret or view mode.
        self.cached_outline.take();
        self.injection_cache.take();
        self.properties.take();
        self.cached_manual_wrap_col.take();
        self.dirty = if self.doc.dirty() {
            self.metrics.is_dirty(&self.doc)
        } else {
            self.doc.rope() != &self.saved
        };
        self.refresh_revision();
    }

    fn replay(&mut self, redo: bool) {
        self.transient_row = None;
        // Rope clones share nodes. The delta tells us which old lines to count.
        let old = self.doc.rope().clone();
        let change = if redo {
            self.doc.redo()
        } else {
            self.doc.undo()
        };
        let Some((delta, _)) = change else { return };
        let old_words =
            DocumentMetrics::count_lines_words(&old, delta.start_line..=delta.old_end_line);
        let current = Location {
            trailing: self.trailing,
            caret: (self.cursor_row, self.cursor_col),
            scroll: self.scroll_row,
            rope: old,
            range: delta.char_start..delta.char_start + delta.old_char_len,
            inserted: delta.new_char_len,
        };
        let prior = if redo {
            self.undo.push(current);
            self.redo.pop()
        } else {
            self.redo.push(current);
            self.undo.pop()
        }
        .expect("location history follows document history");
        (self.cursor_row, self.cursor_col) = prior.caret;
        self.trailing = prior.trailing;
        self.scroll_row = prior.scroll;
        self.ensure_visible();
        self.finish_delta(delta, old_words);
    }

    pub fn undo(&mut self) {
        self.replay(false);
    }
    pub fn redo(&mut self) {
        self.replay(true);
    }
}

impl std::fmt::Debug for MarkdownEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("MarkdownEditor")
            .field("title", &self.title)
            .field("mode", &self.mode)
            .field("lines", &self.line_count())
            .field("dirty", &self.dirty)
            .finish_non_exhaustive()
    }
}

// TextDocument is not Clone. Reconstruct its bounded delta stack only for an
// explicit controller clone; the location records share persistent Rope nodes.
impl Clone for MarkdownEditor {
    fn clone(&self) -> Self {
        use super::TextDocument;
        let first = self.undo.first().map_or(self.doc.rope(), |loc| &loc.rope);
        let mut doc = TextDocument::from_verbatim_str(&first.to_string(), None, 64);
        doc.set_splice_journal(true);
        let point = SelectionSet::point(0);
        let mut replay = |range: Range<usize>, inserted: usize, after: &ropey::Rope| {
            let text = after.slice(range.start..range.start + inserted).to_string();
            doc.replace_range(range, &text, point.clone(), point.clone(), "Markdown");
        };
        for (i, loc) in self.undo.iter().enumerate() {
            let after = self
                .undo
                .get(i + 1)
                .map_or(self.doc.rope(), |next| &next.rope);
            replay(loc.range.clone(), loc.inserted, after);
        }
        for loc in self.redo.iter().rev() {
            replay(
                loc.range.start..loc.range.start + loc.inserted,
                loc.range.len(),
                &loc.rope,
            );
        }
        for _ in &self.redo {
            doc.undo();
        }
        let mut metrics = DocumentMetrics::from_document(&doc, self.telegram_mode);
        metrics.mark_saved(&TextDocument::from_verbatim_str(
            &self.saved.to_string(),
            None,
            64,
        ));
        Self {
            doc,
            metrics,
            saved: self.saved.clone(),
            fences: self.fences.clone(),
            fence_syntax: super::fence_syntax::FenceSyntax::new(self.doc.rope(), &self.fences),
            image_index: self.image_index.clone(),
            last_layout_lines: self.last_layout_lines,
            transient_row: self.transient_row,
            cursor_row: self.cursor_row,
            cursor_col: self.cursor_col,
            scroll_row: self.scroll_row,
            title: self.title.clone(),
            lang: self.lang,
            char_limit: self.char_limit,
            mode: self.mode,
            reading_locked: self.reading_locked,
            pending_nav_checkpoint: self.pending_nav_checkpoint,
            preview_scroll: self.preview_scroll,
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            dirty: self.dirty,
            telegram_mode: self.telegram_mode,
            base_dir: self.base_dir.clone(),
            diagnostics: self.diagnostics.clone(),
            images: self.images.clone(),
            revision: self.revision,
            cached_outline: Default::default(),
            properties: Default::default(),
            injection_cache: Default::default(),
            table_scroll: Default::default(),
            cached_manual_wrap_col: Default::default(),
            refreshed_revision: self.refreshed_revision,
            trailing: self.trailing,
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            width_mode: self.width_mode,
            column_width: self.column_width,
            mouse_cells: self.mouse_cells.clone(),
            mouse_keys: self.mouse_keys.clone(),
            mouse_scrolled: self.mouse_scrolled,
            page: self.page.clone(),
            desired_visual_x: self.desired_visual_x,
            preview_path: self.preview_path.clone(),
            transfer: Default::default(),
            selection_anchor: self.selection_anchor,
            clicks: Default::default(),
            host_request: None,
            clipboard: self.clipboard.clone(),
            osc52_outbox: self.osc52_outbox.clone(),
            file_session: self.file_session,
            zen: self.zen,
            zen_dim: self.zen_dim,
            zen_requested: false,
            overlay: self.overlay.clone(),
            search: self.search.clone(),
        }
    }
}

#[cfg(test)]
#[test]
fn cloned_controller_preserves_save_point_and_both_history_directions() {
    let mut editor = MarkdownEditor::new("hello", "copy", super::UiLang::En);
    editor.handle_paste("α\n");
    editor.mark_saved();
    editor.handle_paste("β");
    editor.undo();
    let mut copy = editor.clone();
    copy.redo();
    assert_eq!(copy.value(), "α\nβhello");
    assert!(copy.is_dirty());
    copy.undo();
    assert!(!copy.is_dirty());
    copy.undo();
    assert!(copy.is_dirty());
    assert_eq!(copy.value(), "hello");
    assert_eq!(editor.value(), "α\nhello");
}

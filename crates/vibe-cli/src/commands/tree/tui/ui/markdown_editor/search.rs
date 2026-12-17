#![deny(unsafe_code)]

use super::*;

#[allow(dead_code)]
#[path = "md_search.rs"]
pub(super) mod md_search;
#[allow(dead_code)]
#[path = "metrics.rs"]
pub(super) mod metrics;
#[cfg(test)]
#[path = "w5_md_metrics_tests.rs"]
mod w5_md_metrics_tests;

#[derive(Default, Debug, Clone)]
pub(super) struct SearchBar {
    pub(super) open: bool,
    pub(super) query: String,
    pub(super) replacement: Option<String>,
    pub(super) editing: bool,
    pub(super) index: usize,
    pub(super) total: usize,
    start_pos: Option<EditorPosition>,
    checkpoint_recorded: bool,
}

impl MarkdownEditor {
    pub(super) fn search_key(&mut self, key: KeyEvent) -> bool {
        use KeyCode::*;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if matches!(key.code, F(2) | F(10)) || ctrl && matches!(key.code, Char('s' | 'S')) {
            return false;
        }
        let replace = ctrl && key.code == Char('r') && self.mode != PreviewMode::Reading;
        let position = self.position();
        let bar = &mut self.search;
        if replace || key.code == F(7) || ctrl && key.code == Char('f') {
            if !bar.open {
                bar.start_pos = Some(position);
                bar.checkpoint_recorded = false;
            }
            bar.open = true;
            bar.replacement = replace.then(String::new);
            bar.editing = false;
        } else if !bar.open {
            return false;
        } else {
            let replace_mode = self.mode != PreviewMode::Reading && bar.replacement.is_some();
            let repl = bar
                .replacement
                .as_mut()
                .filter(|_| replace_mode && bar.editing);
            let field = repl.unwrap_or(&mut bar.query);
            match key.code {
                Esc => {
                    bar.open = false;
                    bar.start_pos = None;
                    bar.checkpoint_recorded = false;
                    return true;
                }
                Tab if replace_mode => bar.editing = !bar.editing,
                Char('a' | 'A') if key.modifiers.contains(KeyModifiers::ALT) => {}
                Char(c) if !ctrl => field.push(c),
                Backspace => {
                    field.pop();
                }
                Enter | F(3) | Up => {}
                _ => return true,
            }
        }
        self.find_match(key);
        true
    }
    fn find_match(&mut self, key: KeyEvent) {
        use KeyCode::*;
        let pos = self.offset((self.cursor_row, self.cursor_col));
        let bar = &self.search;
        let all = key.modifiers.contains(KeyModifiers::ALT) && matches!(key.code, Char('a' | 'A'));
        if self.mode != PreviewMode::Reading
            && bar.total > 0
            && let Some(r) = bar.replacement.clone()
        {
            if all {
                let (text, count) = md_search::replace_all_in_rope(self.doc.rope(), &bar.query, &r);
                if count > 0 {
                    self.apply_doc_edit(0..self.doc.len_chars(), &text);
                    self.clamp_cursor();
                }
            } else if key.code == Enter && self.selection().is_some() {
                self.splice_text(&r);
                return self.find_match(KeyEvent::new(Tab, KeyModifiers::NONE));
            }
        }
        self.begin_move(false);
        let bar = &mut self.search;
        let hits = md_search::find_matches_in_rope(self.doc.rope(), &bar.query);
        let n = hits.len();
        bar.total = n;
        bar.index = 0;
        if n > 0 {
            if !bar.checkpoint_recorded {
                self.pending_nav_checkpoint = bar.start_pos.take();
                bar.checkpoint_recorded = true;
            }
            let prev =
                key.code == Up || key.code == F(3) && key.modifiers.contains(KeyModifiers::SHIFT);
            let next = matches!(key.code, Enter | F(3)) && !prev;
            let i = hits.partition_point(|p| p.start < pos || next && p.start == pos);
            let idx = (i + n - usize::from(prev)) % n;
            bar.index = idx + 1;
            self.selection_anchor = Some(self.doc.line_col(hits[idx].end));
            (self.cursor_row, self.cursor_col) = self.doc.line_col(hits[idx].start);
            self.ensure_visible();
        }
    }
}

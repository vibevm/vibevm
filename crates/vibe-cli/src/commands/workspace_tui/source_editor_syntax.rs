#![deny(unsafe_code)]

use super::{
    Buffer, Rect, Theme,
    source_editor::{SourceEditor, SourceOverlay},
};
use crate::commands::tree::tui::ui::editor::{
    OpenClass,
    minimap::{MinimapTokenColors, build_search_marker_bins},
    syntax::{LanguageChoice, LanguageId, SyntaxDecorationProvider},
};
use ratatui_crossterm::crossterm::event::KeyCode as K;
use std::{ops::Range, sync::Arc};

#[allow(dead_code)]
pub(super) struct SourceSyntaxActionMeta {
    pub(super) id: &'static str,
    pub(super) name_en: &'static str,
    pub(super) name_ru: &'static str,
    pub(super) desc_en: &'static str,
    pub(super) desc_ru: &'static str,
}
pub(super) const SOURCE_SYNTAX_ACTIONS: &[SourceSyntaxActionMeta] = &[SourceSyntaxActionMeta {
    id: "editor.syntax.language",
    name_en: "Language",
    name_ru: "Язык",
    desc_en: "Choose syntax highlighting language for the current editor session",
    desc_ru: "Выбрать язык подсветки синтаксиса для текущего сеанса редактора",
}];

impl SourceEditor {
    // Keep the block caret visible without losing the underlying token style.
    pub(super) fn tint_syntax_caret(&self, body: Rect, buf: &mut Buffer, theme: &Theme) {
        use crate::commands::tree::tui::theme::Role;
        use ratatui_core::style::Modifier;
        let pos = self.position();
        let Some(token) = self.syntax.token_at(pos.line, pos.col) else {
            return;
        };
        let Some(fg) = theme.syntax_style(token).fg else {
            return;
        };
        let accent = theme.color(Role::Accent);
        for y in body.y..body.bottom() {
            for x in body.x..body.right().saturating_sub(self.last_minimap_rect.width) {
                let cell = &mut buf[(x, y)];
                if cell.bg == accent && cell.fg == theme.color(Role::Base) {
                    cell.set_fg(fg).set_bg(theme.color(Role::Base));
                    cell.modifier.insert(Modifier::REVERSED);
                    return;
                }
            }
        }
    }

    fn syntax_viewport(&self) -> Range<usize> {
        let top = self.widget.scroll_top();
        let height = match self.last_body_rect.height {
            0 => 48,
            n => usize::from(n),
        };
        top..(top + height).min(self.document().len_lines())
    }

    pub(super) fn init_syntax(&mut self) {
        let class = if self.plain_only {
            OpenClass::PlainOnly
        } else {
            OpenClass::Full
        };
        let doc = self.widget.document();
        self.syntax
            .attach(doc, class, doc.rope().len_bytes(), self.syntax_viewport());
        self.sync_syntax_decorations();
    }

    pub(super) fn syntax_edited(&mut self) {
        self.syntax
            .on_document_edited(self.widget.document(), self.syntax_viewport());
        self.sync_syntax_decorations();
    }

    pub(super) fn sync_syntax_viewport(&mut self) {
        self.syntax.on_viewport_changed(self.syntax_viewport());
    }

    pub(super) fn poll_syntax(&mut self) -> bool {
        let changed = self.syntax.poll_replies();
        if changed {
            self.sync_syntax_decorations();
        }
        changed
    }

    pub(super) fn has_pending_syntax(&self) -> bool {
        self.syntax.has_pending()
    }

    pub(super) fn syntax_status_label(&self, ascii: bool) -> String {
        self.syntax.status_label(ascii)
    }

    #[cfg(test)]
    pub(super) fn syntax_parse_count(&self) -> u64 {
        self.syntax.parse_count()
    }

    pub(super) fn set_syntax_language_by_id(&mut self, id: Option<&str>) {
        if self.plain_only {
            return;
        }
        let choice = match id {
            None => LanguageChoice::Plain,
            Some("auto") => LanguageChoice::Auto,
            Some(id) => LanguageChoice::Use(LanguageId::new(id)),
        };
        self.syntax
            .set_choice(self.widget.document(), choice, self.syntax_viewport());
        self.sync_syntax_decorations();
    }

    fn sync_syntax_decorations(&mut self) {
        self.widget.decorations_mut().clear();
        self.widget
            .decorations_mut()
            .push(Box::new(SyntaxDecorationProvider::new(
                self.syntax.cache_view(),
            )));
        self.syntax_colors = self
            .syntax
            .sampled_line_tokens()
            .map(|tokens| Arc::new(MinimapTokenColors::from_line_tokens((*tokens).clone())));
    }

    pub(super) fn clear_search_markers(&mut self) {
        self.search_hit_lines.clear();
        self.active_search_line = None;
        self.widget.set_markers(Vec::new());
    }

    pub(super) fn sync_search_markers(&mut self) {
        self.widget.set_markers(build_search_marker_bins(
            &self.search_hit_lines,
            self.active_search_line,
            self.document().len_lines(),
            self.last_body_rect.height.max(1),
        ));
    }

    pub(super) fn language_key(&mut self, mut selected: usize, code: K) {
        let choices = self.syntax.language_choices();
        let len = choices.len() + 2;
        match code {
            K::Up => selected = (selected + len - 1) % len,
            K::Down => selected = (selected + 1) % len,
            K::Enter => {
                self.set_syntax_language_by_id(match selected {
                    0 => Some("auto"),
                    1 => None,
                    i => Some(choices[i - 2].0.as_str()),
                });
                return;
            }
            K::F(9) | K::Esc => return,
            _ => {}
        }
        self.overlay = Some(SourceOverlay::LanguagePicker { selected });
    }

    pub(super) fn draw_language_picker(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        selected: usize,
    ) {
        let choices = self.syntax.language_choices();
        let mut labels = vec![
            self.lang.tr("Automatic", "Автоматически"),
            self.lang.tr("Plain text", "Обычный текст"),
        ];
        labels.extend(choices.iter().map(|(_, label)| label.as_str()));
        self.draw_choices(
            area,
            buf,
            theme,
            selected,
            self.lang.tr(" Language ", " Язык "),
            &labels,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
    use std::time::{Duration, Instant};

    #[test]
    fn source_editor_language_picker_restores_auto_and_samples_beyond_viewport() {
        let mut ed = SourceEditor::from_text(
            &"fn example() {}\n".repeat(800),
            "sample.rs",
            super::super::UiLang::En,
            Default::default(),
            false,
        );
        for code in [K::F(9), K::Up, K::Enter, K::Down, K::Enter] {
            ed.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
        }
        assert_eq!(ed.syntax_status_label(false), "Plain text");
        assert!(!ed.has_pending_syntax());
        for code in [K::F(9), K::Up, K::Enter, K::Enter] {
            ed.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
        }
        assert_eq!(ed.syntax_status_label(false), "Rust");
        let deadline = Instant::now() + Duration::from_secs(5);
        while ed.has_pending_syntax() {
            assert!(Instant::now() < deadline);
            ed.poll_syntax();
            std::thread::sleep(Duration::from_millis(2));
        }
        let colors = ed.syntax_colors.as_ref().unwrap();
        assert!(colors.token_for_line(400).is_some());
        assert!(colors.token_for_line(790).is_some());
    }
}

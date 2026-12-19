#![deny(unsafe_code)]

use super::{
    Buffer, Rect, Theme,
    source_editor::{SourceEditor, SourceOverlay},
};
use crate::commands::tree::tui::ui::editor::{
    OpenClass,
    minimap::build_search_marker_bins,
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

use crate::commands::tree::tui::{
    theme::{Role, Tier},
    ui::editor::decorations::{
        DecorationKind, DecorationProvider, DecorationSpan, INTERACTIVE_PRIORITY,
    },
};
use ratatui_core::style::{Modifier, Style};

struct SearchHighlightProvider {
    ranges: Arc<Vec<Range<usize>>>,
    active: Option<Range<usize>>,
}

impl DecorationProvider for SearchHighlightProvider {
    fn decorate_line(
        &self,
        rope: &ropey::Rope,
        line: usize,
        theme: &Theme,
        out: &mut smallvec::SmallVec<[DecorationSpan; 8]>,
    ) {
        let base = rope.line_to_char(line);
        let end = rope.line_to_char(line + 1);
        let first = self.ranges.partition_point(|r| r.end <= base);
        for hit in self.ranges[first..].iter().take_while(|r| r.start < end) {
            let active = Some(hit) == self.active.as_ref();
            let mut style = if theme.tier() == Tier::T0 {
                Style::default().add_modifier(if active {
                    Modifier::REVERSED | Modifier::UNDERLINED
                } else {
                    Modifier::REVERSED
                })
            } else if active {
                theme.cursor_active()
            } else {
                Style::default()
                    .fg(theme.color(Role::Base))
                    .bg(theme.color(Role::Gold))
            };
            if active {
                style = style.add_modifier(Modifier::BOLD);
            }
            out.push(DecorationSpan {
                char_range: hit.start.saturating_sub(base)..hit.end.min(end) - base,
                kind: DecorationKind::Style(style),
                priority: INTERACTIVE_PRIORITY,
                reveal_range: None,
                action: None,
                diagnostic: None,
            });
        }
    }
}

impl SourceEditor {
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

    pub(super) fn sync_syntax_decorations(&mut self) {
        let page = self.widget.page().enabled;
        self.widget.decorations_mut().clear();
        self.widget.decorations_mut().push(Box::new(
            SyntaxDecorationProvider::new(self.syntax.cache_view()).for_page(page),
        ));
        if !self.search_ranges.is_empty() {
            self.widget
                .decorations_mut()
                .push(Box::new(SearchHighlightProvider {
                    ranges: self.search_ranges.clone(),
                    active: self.active_search_range.clone(),
                }));
        }
        self.syntax_colors = self.syntax.sampled_line_tokens();
    }

    pub(super) fn clear_search_markers(&mut self) {
        self.search_ranges = Arc::default();
        self.active_search_range = None;
        self.sync_syntax_decorations();
        self.search_hit_lines.clear();
        self.active_search_line = None;
        self.widget.set_markers(Vec::new());
    }

    pub(super) fn sync_search_markers(&mut self) {
        self.sync_syntax_decorations();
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

#![deny(unsafe_code)]
use super::{
    EditorOutcome, KeyCode, KeyCode as K, KeyEvent, KeyModifiers as M, MarkdownEditor, PreviewMode,
};
use crate::commands::tree::tui::{
    theme::Theme,
    ui::system::modal::{MenuItem, Modal, ModalBlock, ModalKind, ModalSpec},
};
use ratatui_core::{buffer::Buffer, layout::Rect};

#[derive(Clone, Default)]
pub(super) enum Overlay {
    #[default]
    Closed,
    Actions(usize),
    Goto(String),
}

const ACTIONS: &[(&str, &str, &str, K, M)] = &[
    ("save", "Save", "Сохранить", K::F(2), M::NONE),
    ("find", "Find", "Поиск", K::F(7), M::NONE),
    ("replace", "Replace", "Замена", K::Char('r'), M::CONTROL),
    (
        "goto",
        "Go to line",
        "Перейти к строке",
        K::Char('g'),
        M::CONTROL,
    ),
    (
        "duplicate",
        "Duplicate line",
        "Дублировать строку",
        K::Char('d'),
        M::CONTROL,
    ),
    ("back", "Back", "Назад", K::Left, M::ALT),
    ("forward", "Forward", "Вперёд", K::Right, M::ALT),
    (
        "last",
        "Last edit location",
        "Место последней правки",
        K::Char('e'),
        M::ALT,
    ),
    ("view", "Next mode", "Режим", K::F(3), M::NONE),
    ("image", "Image", "Изображение", K::Char('g'), M::ALT),
    ("split", "Toggle Split", "Рядом", K::F(4), M::NONE),
    (
        "toggle.zen",
        "Toggle Editor Zen",
        "Режим дзен",
        K::F(12),
        M::NONE,
    ),
    (
        "width",
        "Toggle width",
        "Ширина колонки",
        K::Char('u'),
        M::ALT,
    ),
    (
        "telegram",
        "Toggle Telegram",
        "Режим Telegram",
        K::Char('t'),
        M::ALT,
    ),
];

pub(super) fn shortcut(map: &vibe_actions::Keymap, id: &str) -> String {
    let addr = vibe_actions::ActionAddr::new("vibe.markdown.editor", id).expect("Markdown action");
    map.primary_label(&addr).unwrap_or_else(|| "—".into())
}

impl MarkdownEditor {
    pub(crate) fn owns_dialog_key(&self, key: KeyEvent) -> bool {
        match self.overlay {
            Overlay::Closed => {
                self.search.open && matches!(key.code, K::Esc | K::Enter | K::Tab | K::Backspace)
            }
            Overlay::Actions(_) => matches!(key.code, K::Esc | K::Up | K::Down | K::Enter),
            Overlay::Goto(_) => true,
        }
    }

    pub(super) fn overlay_key(&mut self, key: KeyEvent) -> Option<EditorOutcome> {
        let count = ACTIONS.len() - usize::from(!self.file_session);
        match &mut self.overlay {
            Overlay::Closed => match key.code {
                K::F(9) => self.overlay = Overlay::Actions(0),
                K::Char('g' | 'G') if key.modifiers.contains(M::CONTROL) => {
                    self.overlay = Overlay::Goto(String::new());
                }
                _ => return None,
            },
            Overlay::Actions(selected) => match key.code {
                K::Esc | K::F(9) => self.overlay = Overlay::Closed,
                K::Down => *selected = (*selected + 1) % count,
                K::Up => *selected = (*selected + count - 1) % count,
                K::Enter => {
                    let (_, _, _, code, modifiers) = ACTIONS
                        .iter()
                        .filter(|a| self.file_session || a.0 != "toggle.zen")
                        .nth(*selected)
                        .copied()
                        .unwrap();
                    self.overlay = Overlay::Closed;
                    self.search.open = false;
                    if code == K::F(12) {
                        self.zen_requested = true;
                        return Some(EditorOutcome::Keep);
                    }
                    return Some(self.handle_key(KeyEvent::new(code, modifiers)));
                }
                _ => {}
            },
            Overlay::Goto(digits) => match key.code {
                K::Esc => self.overlay = Overlay::Closed,
                K::Char(c) if c.is_ascii_digit() => digits.push(c),
                K::Backspace => {
                    digits.pop();
                }
                K::Enter => {
                    if !digits.is_empty() {
                        let line = digits.parse().unwrap_or(usize::MAX);
                        self.pending_nav_checkpoint = Some(self.position());
                        self.set_cursor_line(line);
                        self.ensure_visible();
                    }
                    self.overlay = Overlay::Closed;
                }
                _ => {}
            },
        }
        Some(EditorOutcome::Keep)
    }

    pub(super) fn draw_overlay(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        map: Option<&vibe_actions::Keymap>,
    ) {
        let selected = match &self.overlay {
            Overlay::Closed => return,
            Overlay::Goto(digits) => {
                let prompt = self.lang.tr("Go to line", "Перейти к строке");
                let text = format!("{prompt}: {digits}");
                let width = usize::from(area.width);
                buf.set_stringn(
                    area.x,
                    area.bottom() - 1,
                    format!("{text:width$}"),
                    width,
                    theme.cursor_active(),
                );
                return;
            }
            Overlay::Actions(selected) => *selected,
        };
        let title = self.lang.tr(" Actions ", " Действия ");
        let labels = ACTIONS
            .iter()
            .filter(|a| self.file_session || a.0 != "toggle.zen")
            .map(|&(id, en, ru, code, mods)| {
                let key = map.map_or_else(
                    || {
                        crate::commands::tree::tui::keymap_bridge::event_to_key(
                            &ratatui_crossterm::crossterm::event::Event::Key(KeyEvent::new(
                                code, mods,
                            )),
                        )
                        .expect("menu key")
                        .to_string()
                    },
                    |map| shortcut(map, id),
                );
                (
                    format!(
                        "{}{}",
                        if id == "toggle.zen" && self.zen {
                            "[x] "
                        } else {
                            ""
                        },
                        self.lang.tr(en, ru)
                    ),
                    format!("({key})"),
                )
            })
            .collect::<Vec<_>>();
        let items = labels
            .iter()
            .enumerate()
            .map(|(i, (label, key))| MenuItem {
                label,
                key,
                group: None,
                danger: false,
                active: i == selected,
            })
            .collect();
        Modal::paint(
            area,
            &ModalSpec {
                kind: ModalKind::Menu,
                title: title.trim(),
                blocks: vec![ModalBlock::MenuItems(items)],
                buttons: vec![],
                focused_button: 0,
                max_width: 54,
                max_height: 24,
                hint_entries: vec![],
            },
            theme,
            buf,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tg_i18n::UiLang;

    #[test]
    fn menu_duplicates_unicode_line_in_one_undo_and_returns_save_outcome() {
        let mut ed = MarkdownEditor::new("αβ\nlast", "doc", UiLang::En);
        for key in [
            K::Right,
            K::F(9),
            K::Down,
            K::Down,
            K::Down,
            K::Down,
            K::Enter,
        ] {
            ed.handle_key(KeyEvent::new(key, M::NONE));
        }
        assert_eq!(ed.value(), "αβ\nαβ\nlast");
        assert_eq!((ed.cursor_row, ed.cursor_col), (1, 1));
        ed.handle_key(KeyEvent::new(K::Char('z'), M::CONTROL));
        assert_eq!(ed.value(), "αβ\nlast");
        ed.handle_key(KeyEvent::new(K::F(9), M::NONE));
        assert_eq!(
            ed.handle_key(KeyEvent::new(K::Enter, M::NONE)),
            EditorOutcome::Accept(ed.value())
        );
    }
}

impl MarkdownEditor {
    pub(super) fn navigate_preview(&mut self, code: KeyCode) {
        let page = self.page_step();
        self.preview_scroll = match code {
            KeyCode::Up => self.preview_scroll.saturating_sub(1),
            KeyCode::Down => self.preview_scroll.saturating_add(1),
            KeyCode::PageUp => self.preview_scroll.saturating_sub(page),
            KeyCode::PageDown => self.preview_scroll.saturating_add(page),
            KeyCode::Home => 0,
            // Rendering can wrap source lines, so its final clamp owns the bound.
            KeyCode::End => usize::MAX,
            _ => self.preview_scroll,
        };
    }

    pub(super) fn ensure_visible(&mut self) {
        self.leave_transient();
        if self.is_page_mode() || self.mode != PreviewMode::Source {
            return;
        }
        let height = usize::from(self.viewport_height);
        if self.cursor_row < self.scroll_row {
            self.scroll_row = self.cursor_row;
        } else if self.cursor_row >= self.scroll_row.saturating_add(height) {
            self.scroll_row = self.cursor_row.saturating_sub(height - 1);
        }
    }
}

impl MarkdownEditor {
    pub(crate) fn inner_ui(&self) -> bool {
        self.search.open || !matches!(self.overlay, Overlay::Closed)
    }
    pub(crate) fn zen_view(
        &mut self,
        active: bool,
        mode: super::PreviewMode,
        preview: usize,
        scroll: usize,
    ) {
        self.zen = active;
        self.set_mode(mode);
        self.preview_scroll = preview;
        self.scroll_row = scroll;
        self.mouse_cells.clear();
        self.mouse_keys.clear();
        self.mouse_scrolled = false;
    }
    pub(crate) fn reading_anchor(&self) -> usize {
        self.preview_scroll
    }
}

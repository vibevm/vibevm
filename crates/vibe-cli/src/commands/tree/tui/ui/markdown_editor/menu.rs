#![deny(unsafe_code)]
use super::{EditorOutcome, KeyCode as K, KeyEvent, KeyModifiers as M, MarkdownEditor};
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
    ("view", "Next mode", "Следующий режим", K::F(3), M::NONE),
    (
        "split",
        "Toggle Split",
        "Раздельный режим",
        K::F(4),
        M::NONE,
    ),
    (
        "width",
        "Toggle width",
        "Ширина колонки",
        K::Char('z'),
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
                K::Down => *selected = (*selected + 1) % ACTIONS.len(),
                K::Up => *selected = (*selected + ACTIONS.len() - 1) % ACTIONS.len(),
                K::Enter => {
                    let (_, _, _, code, modifiers) = ACTIONS[*selected];
                    self.overlay = Overlay::Closed;
                    self.search.open = false;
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
                (self.lang.tr(en, ru), format!("({key})"))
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

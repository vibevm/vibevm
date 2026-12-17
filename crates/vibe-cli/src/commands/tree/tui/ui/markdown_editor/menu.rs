#![deny(unsafe_code)]
use super::{EditorOutcome, KeyCode as K, KeyEvent, KeyModifiers as M, MarkdownEditor};
use crate::commands::tree::tui::{
    theme::{Theme, Tier},
    ui::{active_selection, window::Window},
};
use ratatui_core::{buffer::Buffer, layout::Rect};

#[derive(Clone, Default)]
pub(super) enum Overlay {
    #[default]
    Closed,
    Actions(usize),
    Goto(String),
}

const ACTIONS: &[(&str, &str, K, M)] = &[
    (
        "Save (F2 / Ctrl+S)",
        "Сохранить (F2 / Ctrl+S)",
        K::F(2),
        M::NONE,
    ),
    (
        "Find (F7 / Ctrl+F)",
        "Поиск (F7 / Ctrl+F)",
        K::F(7),
        M::NONE,
    ),
    (
        "Replace (Ctrl+R)",
        "Замена (Ctrl+R)",
        K::Char('r'),
        M::CONTROL,
    ),
    (
        "Go to line (Ctrl+G)",
        "Перейти к строке (Ctrl+G)",
        K::Char('g'),
        M::CONTROL,
    ),
    (
        "Duplicate line (Ctrl+D)",
        "Дублировать строку (Ctrl+D)",
        K::Char('d'),
        M::CONTROL,
    ),
    ("Back (Alt+Left)", "Назад (Alt+Left)", K::Left, M::ALT),
    (
        "Forward (Alt+Right)",
        "Вперёд (Alt+Right)",
        K::Right,
        M::ALT,
    ),
    (
        "Last edit location (Alt+E)",
        "Место последней правки (Alt+E)",
        K::Char('e'),
        M::ALT,
    ),
    ("Next mode (F3)", "Следующий режим (F3)", K::F(3), M::NONE),
    ("Toggle Split (F4)", "Режим Split (F4)", K::F(4), M::NONE),
    (
        "Toggle width (Alt+Z)",
        "Ширина колонки (Alt+Z)",
        K::Char('z'),
        M::ALT,
    ),
    (
        "Toggle Telegram (Alt+T)",
        "Режим Telegram (Alt+T)",
        K::Char('t'),
        M::ALT,
    ),
];

impl MarkdownEditor {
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
                    let (_, _, code, modifiers) = ACTIONS[*selected];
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

    pub(super) fn draw_overlay(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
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
                    theme.selection(),
                );
                return;
            }
            Overlay::Actions(selected) => *selected,
        };
        let title = self.lang.tr(" Actions ", " Действия ");
        let labels = ACTIONS.iter().map(|&(en, ru, _, _)| self.lang.tr(en, ru));
        let longest = labels
            .clone()
            .map(|label| ratatui_core::text::Span::raw(label).width())
            .max()
            .unwrap_or_default();
        let width = area.width.min(longest as u16 + 6);
        let inner = Window::centered(area, buf, title, width, ACTIONS.len() as u16 + 2, theme);
        let height = usize::from(inner.height);
        let first = (selected + 1).saturating_sub(height);
        for (i, label) in labels.enumerate().skip(first).take(height) {
            let y = inner.y + (i - first) as u16;
            let marker = if i == selected && theme.tier() == Tier::T0 {
                ">"
            } else {
                " "
            };
            let mut style = theme.modal_surface();
            if i == selected {
                style = style.patch(active_selection(theme));
            }
            buf.set_style(Rect::new(inner.x, y, inner.width, 1), style);
            buf.set_stringn(
                inner.x,
                y,
                format!("{marker} {label}"),
                usize::from(inner.width),
                style,
            );
        }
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

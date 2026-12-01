//! Keyboard-safe destructive confirmation, independent of screen controllers.

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui_widgets::{
    block::Block,
    borders::BorderType,
    clear::Clear,
    paragraph::{Paragraph, Wrap},
};

use super::{super::theme::Theme, PAD_X, PAD_Y};
use crate::commands::tg_i18n::UiLang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DangerOutcome {
    Pending,
    Cancelled,
    Confirmed,
}

/// The safe choice is selected on every fresh state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DangerModalState {
    pub confirmed_selected: bool,
}

impl DangerModalState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> DangerOutcome {
        if key.kind != KeyEventKind::Press {
            return DangerOutcome::Pending;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('n' | 'N') => DangerOutcome::Cancelled,
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => {
                self.confirmed_selected = !self.confirmed_selected;
                DangerOutcome::Pending
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if self.confirmed_selected {
                    DangerOutcome::Confirmed
                } else {
                    DangerOutcome::Cancelled
                }
            }
            _ => DangerOutcome::Pending,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DangerModal {
    headline: String,
    summary: Vec<String>,
    footer: String,
    lang: UiLang,
}

impl DangerModal {
    #[must_use]
    pub fn new(
        headline: impl Into<String>,
        summary: Vec<String>,
        footer: impl Into<String>,
        lang: UiLang,
    ) -> Self {
        Self {
            headline: headline.into(),
            summary,
            footer: footer.into(),
            lang,
        }
    }

    /// Draws a centered dialog. Content is clipped safely in small areas.
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, state: &DangerModalState) {
        if area.width < 8 || area.height < 6 {
            return;
        }
        let width = area.width.min(76);
        let height = area.height.min(18);
        let popup = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        Clear.render(popup, buf);
        let banner = match self.lang {
            UiLang::En => "⚠ DANGER ZONE",
            UiLang::Ru => "⚠ ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ",
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(theme.danger_border())
            .title(Line::styled(format!(" {banner} "), theme.danger_badge()))
            .style(theme.surface());
        let inner = block.inner(popup);
        block.render(popup, buf);
        let x = inner.x.saturating_add(PAD_X.min(inner.width));
        let w = inner.width.saturating_sub(PAD_X.saturating_mul(2));
        if w == 0 {
            return;
        }
        let top = inner.y.saturating_add(PAD_Y.min(inner.height));
        let bottom = inner.y.saturating_add(inner.height).saturating_sub(PAD_Y);
        if top >= bottom {
            return;
        }
        let button_y = bottom - 1;
        let footer_y = button_y.saturating_sub(2);
        let body_height = footer_y.saturating_sub(top);
        if body_height > 0 {
            let mut lines = vec![
                Line::styled(self.headline.clone(), theme.title()),
                Line::raw(""),
            ];
            lines.extend(
                self.summary
                    .iter()
                    .take(4)
                    .map(|s| Line::styled(format!("• {s}"), theme.text())),
            );
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .render(Rect::new(x, top, w, body_height), buf);
        }
        if footer_y >= top && footer_y < button_y {
            buf.set_stringn(x, footer_y, &self.footer, usize::from(w), theme.dim());
        }
        let (no, yes) = match self.lang {
            UiLang::En => ("[ No ]", "[ Yes, delete ]"),
            UiLang::Ru => ("[ Нет ]", "[ Да, удалить ]"),
        };
        let no_style = if state.confirmed_selected {
            theme.surface()
        } else {
            theme.selection()
        };
        let yes_style = if state.confirmed_selected {
            theme.danger_badge()
        } else {
            theme.surface()
        };
        let (next, _) = buf.set_stringn(x, button_y, no, usize::from(w), no_style);
        let end = x.saturating_add(w);
        let yes_x = next.saturating_add(2).min(end);
        if yes_x < end {
            buf.set_stringn(yes_x, button_y, yes, usize::from(end - yes_x), yes_style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::KeyModifiers;
    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn safe_default_and_navigation() {
        let mut state = DangerModalState::new();
        assert!(!state.confirmed_selected);
        assert_eq!(
            state.handle_key(key(KeyCode::Enter)),
            DangerOutcome::Cancelled
        );
        assert_eq!(
            state.handle_key(key(KeyCode::Right)),
            DangerOutcome::Pending
        );
        assert_eq!(
            state.handle_key(key(KeyCode::Enter)),
            DangerOutcome::Confirmed
        );
        assert_eq!(
            state.handle_key(key(KeyCode::Esc)),
            DangerOutcome::Cancelled
        );
        assert_eq!(
            state.handle_key(key(KeyCode::Char('N'))),
            DangerOutcome::Cancelled
        );
        state.handle_key(key(KeyCode::BackTab));
        assert_eq!(
            state.handle_key(key(KeyCode::Char(' '))),
            DangerOutcome::Cancelled
        );
    }

    #[test]
    fn localized_banners_render() {
        for (lang, banner) in [
            (UiLang::En, "DANGER ZONE"),
            (UiLang::Ru, "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ"),
        ] {
            let area = Rect::new(0, 0, 80, 20);
            let mut buf = Buffer::empty(area);
            DangerModal::new(
                "Delete repository",
                vec!["Data will be lost".into()],
                "Irreversible",
                lang,
            )
            .render(area, &mut buf, &Theme::default(), &DangerModalState::new());
            let text: String = (0..area.height)
                .flat_map(|y| (0..area.width).map(move |x| (x, y)))
                .map(|p| buf[p].symbol())
                .collect();
            assert!(text.contains(banner));
        }
    }
}

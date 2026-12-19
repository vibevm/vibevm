#![deny(unsafe_code)]
//! Keyboard-safe destructive confirmation, independent of screen controllers.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#dialogs");

use super::super::theme::Theme;
use super::hit_map::{HitMap, HitTarget};
use super::modal_frame::{
    MODAL_BUTTON_GAP, ModalAir, ModalButton, popup_size, render_centered_buttons,
};
use super::window::Window;
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui_widgets::paragraph::{Paragraph, Wrap};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_PROMPT: AtomicU64 = AtomicU64::new(1);
use crate::commands::tg_i18n::UiLang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DangerOutcome {
    Pending,
    Cancelled,
    Confirmed,
}

/// The safe choice is selected on every fresh state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DangerModalState {
    pub confirmed_selected: bool,
    id: u64,
}

impl Default for DangerModalState {
    fn default() -> Self {
        Self {
            confirmed_selected: false,
            id: NEXT_PROMPT.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl DangerModalState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn prompt_id(&self) -> u64 {
        self.id
    }

    pub(crate) fn mouse_focus(&mut self, prompt: u64, approve: bool) -> bool {
        if self.id != prompt {
            return false;
        }
        self.confirmed_selected = approve;
        true
    }

    pub(crate) fn mouse_action(&self, prompt: u64, approve: bool) -> DangerOutcome {
        if self.id != prompt {
            return DangerOutcome::Pending;
        }
        if approve {
            DangerOutcome::Confirmed
        } else {
            DangerOutcome::Cancelled
        }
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
    cancel_label: Option<String>,
    confirm_label: Option<String>,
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
            cancel_label: None,
            confirm_label: None,
        }
    }

    #[must_use]
    pub fn with_buttons(mut self, cancel: impl Into<String>, confirm: impl Into<String>) -> Self {
        self.cancel_label = Some(cancel.into());
        self.confirm_label = Some(confirm.into());
        self
    }

    /// Draws a centered dialog. Content is clipped safely in small areas.
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, state: &DangerModalState) {
        self.render_impl(area, buf, theme, state, None);
    }

    pub(crate) fn render_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        state: &DangerModalState,
        hits: &mut HitMap,
    ) {
        hits.block(area);
        self.render_impl(area, buf, theme, state, Some(hits));
    }

    fn render_impl(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        state: &DangerModalState,
        hits: Option<&mut HitMap>,
    ) {
        if area.width < 8 || area.height < 6 {
            return;
        }
        let (warn, bullet) = if theme.tier().uses_ascii_frames() {
            ("!", "-")
        } else {
            ("⚠", "•")
        };
        let banner = match self.lang {
            UiLang::En => "DANGER ZONE",
            UiLang::Ru => "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ",
        };
        let (no, yes) = match self.lang {
            UiLang::En => ("[ No ]", "[ Yes, delete ]"),
            UiLang::Ru => ("[ Нет ]", "[ Да, удалить ]"),
        };
        let no = self.cancel_label.as_deref().unwrap_or(no);
        let yes = self.confirm_label.as_deref().unwrap_or(yes);
        let title = Line::styled(format!(" {warn} {banner} "), theme.danger_badge());
        let mut lines = vec![Line::styled(self.headline.as_str(), theme.title())];
        lines.extend(
            self.summary
                .iter()
                .take(4)
                .map(|s| Line::styled(format!("{bullet} {s}"), theme.text())),
        );
        let button_cols =
            Line::raw(no).width() + usize::from(MODAL_BUTTON_GAP) + Line::raw(yes).width();
        let cols = lines
            .iter()
            .map(Line::width)
            .max()
            .unwrap_or_default()
            .max(button_cols)
            .max(title.width() + 2)
            .max(Line::raw(self.footer.as_str()).width());
        let content_cols = u16::try_from(cols).unwrap_or(u16::MAX);
        let footer_rows = u16::from(!self.footer.is_empty());
        let gap_slots = 1 + footer_rows + u16::from(lines.len() > 1);
        // Resolve horizontal padding first: wrapping determines the vertical budget.
        let size = |rows| popup_size(area, content_cols, rows, gap_slots, 36, 76, 8, 18);
        let measure = Rect::new(0, 0, size(0).0 - 2, 0);
        let wrap_width = ModalAir::for_inner(measure, 0, 0, content_cols)
            .content_rect(measure)
            .width;
        let wrap = Wrap { trim: false };
        let body_rows = Paragraph::new(lines.clone())
            .wrap(wrap)
            .line_count(wrap_width);
        let rows = u16::try_from(body_rows + 1 + usize::from(footer_rows)).unwrap_or(u16::MAX);
        let (width, height) = size(rows);
        let inner = Window::centered_with(
            area,
            buf,
            title,
            width,
            height,
            theme.danger_border(),
            theme,
        );
        let air = ModalAir::for_inner(inner, rows, gap_slots, content_cols);
        let content = air.content_rect(inner);
        let button_y = content.bottom() - 1;
        let mut body_end = button_y - air.block_gap;
        if footer_rows > 0 {
            let footer_y = body_end - 1;
            buf.set_stringn(
                content.x,
                footer_y,
                &self.footer,
                usize::from(content.width),
                theme.dim(),
            );
            body_end = footer_y - air.block_gap;
        }
        if air.block_gap > 0 && lines.len() > 1 {
            lines.insert(1, Line::raw(""));
        }
        Paragraph::new(lines).wrap(wrap).render(
            Rect {
                height: body_end - content.y,
                ..content
            },
            buf,
        );

        let button = |label, approve| ModalButton {
            label,
            style: if state.confirmed_selected != approve {
                theme.modal_surface()
            } else if approve {
                theme.danger_badge()
            } else {
                theme.selection()
            },
            hit: Some(HitTarget::Danger {
                prompt: state.id,
                approve,
            }),
        };
        render_centered_buttons(
            Rect::new(content.x, button_y, content.width, 1),
            buf,
            &[button(no, false), button(yes, true)],
            hits,
        );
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
    fn rendered_buttons_are_exact_and_prompt_bound() {
        for lang in [UiLang::En, UiLang::Ru] {
            let area = Rect::new(0, 0, 80, 24);
            let mut buf = Buffer::empty(area);
            let mut hits = HitMap::default();
            let state = DangerModalState::new();
            let modal = DangerModal::new("Delete", vec![], "Irreversible", lang);
            modal.render_with_hits(area, &mut buf, &Theme::default(), &state, &mut hits);
            assert_eq!(hits.hit(0, 0), Some(HitTarget::Block));
            let mut yes = None;
            for y in 0..area.height {
                for x in 0..area.width {
                    if let Some(HitTarget::Danger {
                        prompt,
                        approve: true,
                    }) = hits.hit(x, y)
                    {
                        yes.get_or_insert((x, y, prompt));
                    }
                }
            }
            let (x, y, prompt) = yes.unwrap();
            assert_eq!(buf[(x, y)].symbol(), "[");
            assert_eq!(hits.hit(x - 1, y), Some(HitTarget::Block));
            assert_eq!(state.mouse_action(prompt, true), DangerOutcome::Confirmed);
            let mut next = DangerModalState::new();
            assert_eq!(next.mouse_action(prompt, true), DangerOutcome::Pending);
            assert!(!next.mouse_focus(prompt, true));
            assert!(!next.confirmed_selected);
        }
    }

    #[test]
    fn custom_button_labels_have_exact_hit_regions() {
        let area = Rect::new(0, 0, 120, 30);
        let state = DangerModalState::new();
        let mut buf = Buffer::empty(area);
        let mut hits = HitMap::default();
        DangerModal::new("Purge?", vec![], "Permanent", UiLang::En)
            .with_buttons("[ Cancel ]", "[ Purge permanently ]")
            .render_with_hits(area, &mut buf, &Theme::default(), &state, &mut hits);
        for (approve, label) in [(false, "[ Cancel ]"), (true, "[ Purge permanently ]")] {
            let cells: Vec<_> = (0..30)
                .flat_map(|y| (0..120).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    hits.hit(x, y)
                        == Some(HitTarget::Danger {
                            prompt: state.id,
                            approve,
                        })
                })
                .collect();
            assert_eq!(cells.len(), label.len());
            let rendered: String = cells.iter().map(|&p| buf[p].symbol()).collect();
            assert_eq!(rendered, label);
            let (x, y) = cells[0];
            assert_eq!(hits.hit(x - 1, y), Some(HitTarget::Block));
            assert_eq!(hits.hit(x + label.len() as u16, y), Some(HitTarget::Block));
        }
        assert!(!state.confirmed_selected);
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

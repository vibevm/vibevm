//! Keyboard-safe destructive confirmation, independent of screen controllers.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#dialogs");

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui_widgets::{
    block::Block,
    borders::BorderType,
    clear::Clear,
    paragraph::{Paragraph, Wrap},
};

use super::hit_map::{HitMap, HitTarget};
use super::{super::theme::Theme, PAD_X, PAD_Y};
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
        mut hits: Option<&mut HitMap>,
    ) {
        if area.width < 8 || area.height < 6 {
            return;
        }
        let width = area.width.min(76);
        let w = width.saturating_sub(2 + 2 * PAD_X).max(1) as usize;
        let rows = |s: &str| Line::raw(s).width().div_ceil(w).max(1);
        let body_rows = rows(&self.headline)
            + 1
            + self
                .summary
                .iter()
                .take(4)
                .map(|s| rows(&format!("• {s}")))
                .sum::<usize>();
        let needed = body_rows + 4 + 2 * PAD_Y as usize + 2;
        let height = area.height.min(needed.clamp(10, 18) as u16);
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
        let no = self.cancel_label.as_deref().unwrap_or(no);
        let yes = self.confirm_label.as_deref().unwrap_or(yes);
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
        if let Some(hits) = hits.as_deref_mut() {
            let full = Line::raw(no).width() as u16;
            if next.saturating_sub(x) == full {
                hits.push(
                    Rect::new(x, button_y, full, 1),
                    HitTarget::Danger {
                        prompt: state.id,
                        approve: false,
                    },
                );
            }
        }
        let yes_x = next.saturating_add(2).min(end);
        if yes_x < end {
            let (after, _) =
                buf.set_stringn(yes_x, button_y, yes, usize::from(end - yes_x), yes_style);
            let full = Line::raw(yes).width() as u16;
            if after.saturating_sub(yes_x) == full
                && let Some(hits) = hits
            {
                hits.push(
                    Rect::new(yes_x, button_y, full, 1),
                    HitTarget::Danger {
                        prompt: state.id,
                        approve: true,
                    },
                );
            }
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

#![deny(unsafe_code)]
//! Keyboard-safe destructive confirmation, independent of screen controllers.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#dialogs");

use super::super::theme::{Role, Theme, Tier};
pub use super::danger_modal_rich::{ConfirmTone, DangerRow};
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
    pub(super) id: u64,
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

    pub fn normal() -> Self {
        Self {
            confirmed_selected: true,
            ..Self::new()
        }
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

#[derive(Debug, Clone, Default)]
pub(super) struct Rich {
    pub(super) alternate: Option<(String, bool)>,
    pub(super) tone: ConfirmTone,
    icon: Option<String>,
    pub(super) highlight: Option<(String, Role)>,
    pub(super) sub: Option<String>,
    pub(super) title: Option<String>,
    pub(super) affected: Option<(String, Vec<DangerRow>, Option<String>)>,
    pub(super) notes: Vec<(String, Role, String)>,
    pub(super) offset: (i16, i16),
    pub(super) width: Option<u16>,
    pub(super) fields: Vec<(String, String)>,
    pub(super) footnote: Option<String>,
    pub(super) anchor: Option<(u16, u16)>,
    pub(super) secondary: bool,
    pub(super) reason: Option<(String, String)>,
}
#[derive(Debug, Clone)]
pub struct DangerModal {
    pub(super) rich: Rich,
    pub(super) headline: String,
    pub(super) summary: Vec<String>,
    pub(super) footer: String,
    pub(super) lang: UiLang,
    pub(super) cancel_label: Option<String>,
    pub(super) confirm_label: Option<String>,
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
            rich: Rich::default(),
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

    pub fn with_tone(mut self, tone: ConfirmTone) -> Self {
        self.rich.tone = tone;
        self
    }
    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.rich.icon = Some(icon.into());
        self
    }
    pub fn with_subheadline(mut self, text: impl Into<String>) -> Self {
        self.rich.sub = Some(text.into());
        self
    }
    pub fn with_highlighted_headline(
        mut self,
        prefix: impl Into<String>,
        highlight: impl Into<String>,
        role: Role,
    ) -> Self {
        self.headline = prefix.into();
        self.rich.highlight = Some((highlight.into(), role));
        self
    }
    fn ink(&self) -> Role {
        match self.rich.tone {
            ConfirmTone::Danger => Role::Danger,
            ConfirmTone::Normal => Role::Iris,
        }
    }
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.rich.title = Some(title.into());
        self
    }
    pub fn with_affected(
        mut self,
        header: impl Into<String>,
        rows: Vec<DangerRow>,
        summary_line: Option<String>,
    ) -> Self {
        self.rich.affected = Some((header.into(), rows, summary_line));
        self
    }
    pub fn with_unaffected(mut self, notes: Vec<(String, Role, String)>) -> Self {
        self.rich.notes = notes;
        self
    }
    pub fn with_offset(mut self, dx: i16, dy: i16) -> Self {
        self.rich.offset = (dx, dy);
        self
    }
    pub fn with_max_width(mut self, w: u16) -> Self {
        self.rich.width = Some(w);
        self
    }

    fn render_rich(
        &self,
        a: Rect,
        buf: &mut Buffer,
        t: &Theme,
        state: &DangerModalState,
        hits: Option<&mut HitMap>,
        title: Line<'static>,
    ) {
        if a.width < 8 || a.height < 6 {
            return;
        }
        let r = &self.rich;
        let w = r.width.unwrap_or(70).clamp(8, a.width);
        let cols = usize::from(w - 6);
        let tier = t.tier();
        let lines = self.lines(t, cols);
        let h = (lines.len() + 7 + 2 * usize::from(r.footnote.is_some())
            - usize::from(r.secondary && lines.len() > 11))
        .min(a.height as usize) as u16;
        let shift = |space: u16, d: i16| (space / 2).saturating_add_signed(d).min(space);
        let mut p = Rect::new(
            a.x + shift(a.width - w, r.offset.0),
            a.y + shift(a.height - h, r.offset.1),
            w,
            h,
        );
        if let Some((x, y)) = r.anchor {
            p.x = x.clamp(a.x, a.right() - w);
            p.y = y.saturating_add(2).clamp(a.y, a.bottom() - h);
            if p.y <= y && y >= a.y + h {
                p.y = y - h;
            }
        }
        let inner = Window::paint_popup(a, buf, title, p, t.role_fg(self.ink()), t, true);
        if tier != Tier::T0 {
            buf.set_style(inner, t.panel());
            if let Some(bg) = t.panel().bg {
                for pos in p.positions().filter(|pos| !inner.contains(*pos)) {
                    buf[pos].bg = bg;
                }
            }
        }
        if tier == Tier::T0 {
            for y in [p.y, p.bottom() - 1] {
                for x in inner.x..inner.right() {
                    if buf[(x, y)].symbol() == "=" {
                        buf[(x, y)].set_symbol("-");
                    }
                }
            }
        }
        if tier == Tier::T3 {
            let shadow = Rect::new(p.x + 1, p.y + 1, w, h).intersection(a);
            for pos in shadow.positions().filter(|pos| !p.contains(*pos)) {
                buf[pos].reset();
                buf[pos].set_style(t.popup_shadow());
            }
        }
        if let Some((x, y)) = r.anchor
            && let Some((_, path)) = r.fields.first()
            && a.contains((x, y).into())
            && (y < p.y || y >= p.bottom())
        {
            use unicode_width::UnicodeWidthStr;
            let width = path.width().min(usize::from(a.right() - x)) as u16;
            buf.set_style(
                Rect::new(x, y, width, 1),
                t.section_badge(Role::Iris)
                    .remove_modifier(ratatui_core::style::Modifier::REVERSED),
            );
        }
        self.paint_content(inner, buf, t, state, hits, lines);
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
        if self.rich.tone == ConfirmTone::Normal
            || self.rich.icon.is_some()
            || self.rich.highlight.is_some()
            || self.rich.sub.is_some()
            || self.rich.title.is_some()
            || self.rich.affected.is_some()
            || !self.rich.notes.is_empty()
            || self.rich.width.is_some()
            || self.rich.offset != (0, 0)
        {
            let normal = self.rich.tone == ConfirmTone::Normal;
            let banner = self.rich.title.as_deref().unwrap_or(if normal {
                self.lang.tr("Confirmation", "Подтверждение")
            } else {
                banner
            });
            let warn = self
                .rich
                .icon
                .as_deref()
                .unwrap_or(if normal { "‖" } else { warn });
            let warn = if theme.tier() == Tier::T0 {
                match warn {
                    "‖" => "||",
                    "⚠" => "!",
                    "⇄" => "<->",
                    _ => warn,
                }
            } else {
                warn
            };
            let banner = super::system::wrap::display(banner, theme.tier());
            let title = Line::styled(format!(" {warn} {banner} "), theme.role_fg_bold(self.ink()));
            return self.render_rich(area.intersection(buf.area), buf, theme, state, hits, title);
        }
        let (no, yes) = match self.lang {
            UiLang::En => ("[ No ]", "[ Yes, delete ]"),
            UiLang::Ru => ("[ Нет ]", "[ Да, удалить ]"),
        };
        let no = self.cancel_label.as_deref().unwrap_or(no);
        let yes = self.confirm_label.as_deref().unwrap_or(yes);
        let banner = super::system::wrap::display(banner, theme.tier());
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
        use DangerOutcome::*;
        use KeyCode::*;
        let mut state = DangerModalState::new();
        assert!(!state.confirmed_selected);
        for (code, outcome) in [
            (Enter, Cancelled),
            (Tab, Pending),
            (Enter, Confirmed),
            (Esc, Cancelled),
            (Char('N'), Cancelled),
            (BackTab, Pending),
            (Char(' '), Cancelled),
        ] {
            assert_eq!(state.handle_key(key(code)), outcome);
        }
    }

    #[test]
    fn normal_focus() {
        let mut s = DangerModalState::normal();
        use DangerOutcome::*;
        use KeyCode::*;
        for (k, want) in [
            (Enter, Confirmed),
            (Esc, Cancelled),
            (Tab, Pending),
            (Enter, Cancelled),
        ] {
            assert_eq!(s.handle_key(key(k)), want);
        }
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
            let prompt = state.id;
            let target = HitTarget::Danger {
                prompt,
                approve: true,
            };
            let pos = area
                .positions()
                .find(|p| hits.hit(p.x, p.y) == Some(target))
                .unwrap();
            let (x, y) = (pos.x, pos.y);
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
            let modal = DangerModal::new("Delete repository", vec![], "", lang);
            let state = DangerModalState::new();
            let theme = Theme::default();
            modal.render(area, &mut buf, &theme, &state);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains(banner));
            modal
                .with_title("Reset?")
                .with_offset(100, -100)
                .with_max_width(64)
                .with_affected("Grants", vec![], Some("2 grants".into()))
                .render(area, &mut buf, &theme, &state);
            let rich: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(rich.contains("Reset?") && rich.contains("2 grants") && rich.contains("Tab"));
        }
    }
}

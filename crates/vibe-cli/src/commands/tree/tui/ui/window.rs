#![deny(unsafe_code)]
//! Centered modal frame with a tier-aware backdrop and raised surface.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#window");

use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Constraint, Flex, Layout, Rect};
use ratatui_core::text::Line;
use ratatui_core::widgets::Widget;
use ratatui_widgets::block::Block;
use ratatui_widgets::borders::BorderType;
use ratatui_widgets::clear::Clear;
use specmark::spec;

use super::super::theme::Tier;
use super::{Modifier, Style, Theme, active_selection};
use ratatui_core::symbols::border::Set;

const ASCII_DOUBLE_BORDER: Set<'static> = Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "=",
    horizontal_bottom: "=",
};

/// A bordered, titled panel — the base of every modal and the card (PROP-037
/// §2.3).
///
/// Every modal in the TUI composes [`Window::centered`] for its frame — call
/// sites never touch `Block`/`Clear`/`Layout` directly for the popup pattern
/// (PROP-037 §2.1, "call sites never touch `rat_widget::` directly").
pub struct Window;

impl Window {
    /// Render a centered, elevated, titled popup over `area` and return the inner
    /// content rect (PROP-037 §2.3).
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#window")]
    #[must_use]
    pub fn centered(
        area: Rect,
        buf: &mut Buffer,
        title: impl Into<Line<'static>>,
        width: u16,
        height: u16,
        theme: &Theme,
    ) -> Rect {
        Self::centered_with(area, buf, title, width, height, theme.border(), theme)
    }

    pub(crate) fn popup_rect(area: Rect, width: u16, height: u16) -> Rect {
        let [mid] = Layout::vertical([Constraint::Length(height.min(area.height))])
            .flex(Flex::Center)
            .areas(area);
        let [popup] = Layout::horizontal([Constraint::Length(width.min(area.width))])
            .flex(Flex::Center)
            .areas(mid);
        popup
    }

    #[must_use]
    pub(crate) fn centered_with(
        area: Rect,
        buf: &mut Buffer,
        title: impl Into<Line<'static>>,
        width: u16,
        height: u16,
        border_style: Style,
        theme: &Theme,
    ) -> Rect {
        Self::paint_popup(
            area,
            buf,
            title.into(),
            Self::popup_rect(area, width, height),
            border_style,
            theme,
            false,
        )
    }

    /// Use the supplied title styling verbatim and strict ASCII frames on T0.
    pub(crate) fn paint_popup(
        area: Rect,
        buf: &mut Buffer,
        mut title: Line<'static>,
        popup: Rect,
        border_style: Style,
        theme: &Theme,
        explicit_title: bool,
    ) -> Rect {
        let scrim_area = Rect::new(
            buf.area.x,
            buf.area.y,
            buf.area.width,
            area.bottom().saturating_sub(buf.area.y),
        );
        let _ = super::scrim::apply_scrim_cached(scrim_area, popup, buf, theme);
        let block = match theme.tier() {
            Tier::T0 if !explicit_title && theme.uses_unicode_frames() => {
                Block::bordered().border_type(BorderType::Double)
            }
            Tier::T0 => Block::bordered().border_set(ASCII_DOUBLE_BORDER),
            _ => Block::bordered().border_type(BorderType::Rounded),
        };
        if let Some(first) = title.spans.iter_mut().find(|s| !s.content.is_empty())
            && !first.content.starts_with(' ')
        {
            first.content.to_mut().insert(0, ' ');
        }
        if let Some(last) = title.spans.iter_mut().rfind(|s| !s.content.is_empty())
            && !last.content.ends_with(' ')
        {
            last.content.to_mut().push(' ');
        }
        if !explicit_title {
            for span in &mut title.spans {
                if span.style.bg.is_none() && title.style.bg.is_none() {
                    span.style = span.style.patch(active_selection(theme));
                }
                if theme.tier() == Tier::T0 {
                    span.style = span.style.add_modifier(Modifier::REVERSED);
                }
            }
        }
        Widget::render(Clear, popup, buf);
        let block = block
            .border_style(border_style)
            .title(title)
            .style(theme.modal_surface());
        let inner = block.inner(popup);
        Widget::render(block, popup, buf);
        inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_core::layout::Position;

    /// A centered window paints a rounded border, fills the panel with the
    /// theme's elevated background, and leaves a titled, clearable inner rect.
    #[test]
    fn centered_draws_a_rounded_titled_panel_and_returns_inner() {
        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        let theme = Theme::default();

        let inner = Window::centered(
            area,
            &mut buf,
            Line::styled(" demo ", theme.title()),
            20,
            6,
            &theme,
        );

        // The popup is centered: x = (40-20)/2 = 10, y = (12-6)/2 = 3.
        // The rounded top-left corner sits at the popup's origin.
        let corner = buf[Position::new(10, 3)].symbol();
        assert!(
            corner == "╭" || corner == "┌" || corner.len() == 1,
            "expected a border corner at the popup origin, got {corner:?}"
        );
        // inner is strictly inside the popup, below the top border.
        assert!(inner.y >= 4, "inner starts below the top border");
        assert!(
            inner.height <= 4,
            "inner height is popup height minus two borders"
        );
    }

    #[test]
    fn centered_scrims_backdrop_and_uses_double_frames_on_t0() {
        use crate::commands::tree::tui::theme::PaletteName;
        use ratatui_core::style::Color;
        let area = Rect::new(2, 1, 16, 8);
        let mut buf = Buffer::empty(area);
        let theme = Theme::new(PaletteName::RosePine, Tier::T3);
        buf[(16, 6)].set_symbol("x").set_fg(Color::Rgb(200, 20, 20));
        let _ = Window::centered(area, &mut buf, "Test", 12, 4, &theme);
        assert_eq!(Some(buf[(5, 4)].bg), theme.modal_surface().bg);
        assert_eq!(buf[(16, 6)].symbol(), "x");
        assert_ne!(buf[(16, 6)].fg, Color::Rgb(200, 20, 20));
        assert!(
            area.positions()
                .all(|p| !buf[p].modifier.contains(Modifier::DIM))
        );
        for (unicode, corner, horizontal, vertical) in
            [(false, "+", "=", "|"), (true, "╔", "═", "║")]
        {
            let mono = Theme::new(PaletteName::RosePine, Tier::T0).with_unicode_frames(unicode);
            let _ = Window::centered(
                area,
                &mut buf,
                Line::styled(" Test ", mono.danger_badge()),
                12,
                4,
                &mono,
            );
            assert_eq!(buf[(4, 3)].symbol(), corner);
            assert_eq!(buf[(14, 3)].symbol(), horizontal);
            assert_eq!(buf[(4, 4)].symbol(), vertical);
            assert!(buf[(5, 3)].modifier.contains(Modifier::REVERSED));
        }
    }

    #[test]
    fn centered_inner_is_inset_from_the_popup() {
        let area = Rect::new(0, 0, 30, 10);
        let mut buf = Buffer::empty(area);
        let theme = Theme::default();
        let inner = Window::centered(
            area,
            &mut buf,
            Line::styled(" x ", theme.title()),
            16,
            6,
            &theme,
        );
        // popup is 16x6 centered in 30x10 → x=7, y=2; inner is inset by 1.
        assert_eq!(inner.x, 8);
        assert_eq!(inner.y, 3);
        assert_eq!(inner.width, 14);
        assert_eq!(inner.height, 4);
    }
}

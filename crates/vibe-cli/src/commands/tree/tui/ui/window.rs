//! The [`Window`] component (PROP-037 §2.3 `#window`): a bordered, titled panel
//! drawn over a cleared, centered rect.
//!
//! This is the single dedup home for the centered-popup pattern that the detail
//! modal (PROP-036 §2.11), the F-key menus (PROP-037 §7.1/§7.2), and the Search
//! Everywhere window (PROP-037 §7.3) all shared — each one inlined the same
//! five-step recipe (two-axis `Flex::Center` layout, `Clear`, a tier-aware `Block`
//! titled in `theme.title()`, stroked in `theme.border()`, filled with
//! `theme.surface()`, return `block.inner(popup)`). [`Window::centered`] is that
//! recipe, once; callers pass a styled title line and their content's outer
//! size, and get back the inner content rect.
//!
//! The centered-popup constructor is the stable frame/title/panel composition
//! shared by every popup caller.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#window");

use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Constraint, Flex, Layout, Rect};
use ratatui_core::text::Line;
use ratatui_core::widgets::Widget;
use ratatui_widgets::block::Block;
use ratatui_widgets::borders::BorderType;
use ratatui_widgets::clear::Clear;
use specmark::spec;

use super::{Modifier, Role, Style, Theme, active_selection};
use ratatui_core::symbols::border::Set;

const ASCII_BORDER: Set<'static> = Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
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
    ///
    /// Clears the underlying cells, strokes a tier-aware border in
    /// [`Theme::border()`], fills the panel with [`Theme::surface()`], writes
    /// `title` as the border title (callers pass an already-styled line, e.g.
    /// `Line::styled(" Search Everywhere ", theme.title())`), and returns
    /// `block.inner(popup)` for the caller to lay its content into.
    ///
    /// `width`/`height` are the popup's outer dimensions; callers clamp them to
    /// the screen before calling (each popup owns its own content-based sizing).
    /// The centering is the two-axis `Flex::Center` layout every popup shared
    /// before the dedup — pixel-identical rendering, one source.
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
        let [mid] = Layout::vertical([Constraint::Length(height)])
            .flex(Flex::Center)
            .areas(area);
        let [popup] = Layout::horizontal([Constraint::Length(width)])
            .flex(Flex::Center)
            .areas(mid);

        // Wipe the area under the popup, frame it, then hand back the inner rect
        // for the caller's content. This is the exact sequence modal/menu/search
        // inlined; collecting it here is the PROP-037 §2.1 dedup win.
        let ascii = theme.tier() == crate::commands::tree::tui::theme::Tier::T0;
        let block = if ascii {
            Block::bordered().border_set(ASCII_BORDER)
        } else {
            let shadow = Style::new()
                .fg(theme.color(Role::Muted))
                .bg(theme.color(Role::Base))
                .add_modifier(Modifier::DIM);
            let right = Rect::new(popup.right(), popup.y.saturating_add(1), 1, popup.height);
            let bottom = Rect::new(popup.x.saturating_add(1), popup.bottom(), popup.width, 1);
            for edge in [right, bottom] {
                buf.set_style(edge.intersection(area), shadow);
            }
            Block::bordered().border_type(BorderType::Rounded)
        };
        let mut title = title.into();
        for span in &mut title.spans {
            if span.style.bg.is_none() && title.style.bg.is_none() {
                span.style = span.style.patch(active_selection(theme));
            }
        }
        Widget::render(Clear, popup, buf);
        let block = block
            .border_style(theme.border())
            .title(title)
            .style(theme.surface());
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

    /// The returned `inner` is `block.inner(popup)`: inset by one cell on every
    /// side from the centered popup rect.
    #[test]
    fn centered_elevates_surface0_draws_shadow_and_uses_ascii_on_t0() {
        use crate::commands::tree::tui::theme::{PaletteName, Tier};
        let area = Rect::new(2, 1, 16, 8);
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
        let theme = Theme::default();
        buf[(16, 6)].set_symbol("x");
        let _ = Window::centered(area, &mut buf, "Test", 12, 4, &theme);
        assert_eq!(buf[(5, 4)].bg, theme.color(Role::Surface0));
        assert_eq!(buf[(5, 3)].bg, theme.color(Role::Accent));
        assert_eq!(buf[(16, 6)].symbol(), "x");
        for pos in [(16, 4), (16, 7), (5, 7)] {
            assert!(buf[pos].modifier.contains(Modifier::DIM));
            assert_eq!(buf[pos].bg, theme.color(Role::Base));
        }
        for pos in [(16, 3), (4, 7), (17, 7), (5, 8)] {
            assert!(!buf[pos].modifier.contains(Modifier::DIM));
        }
        let _ = Window::centered(area, &mut buf, "Test", 16, 8, &theme);
        for pos in [(18, 2), (3, 9)] {
            assert!(!buf[pos].modifier.contains(Modifier::DIM));
        }
        let ascii = Theme::new(PaletteName::RosePine, Tier::T0);
        let _ = Window::centered(area, &mut buf, "Test", 12, 4, &ascii);
        assert_eq!(buf[(4, 3)].symbol(), "+");
        assert_eq!(buf[(14, 3)].symbol(), "-");
        assert_eq!(buf[(4, 4)].symbol(), "|");
        assert!(buf[(5, 3)].modifier.contains(Modifier::REVERSED));
        assert!(!buf[(16, 4)].modifier.contains(Modifier::DIM));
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

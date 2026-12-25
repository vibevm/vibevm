#![deny(unsafe_code)]
use super::*;
use ratatui_core::{symbols::border::Set, text::Line, widgets::Widget};
use ratatui_widgets::{block::Block, borders::BorderType};
pub(crate) struct PanelSpec<'a> {
    pub title: &'a str,
    pub focused: bool,
    pub min_content_width: u16,
}
pub(crate) struct PanelLayout {
    pub outer: Rect,
    pub inner: Rect,
}
pub struct ChromePanelSpec<'a> {
    pub left_title: Line<'a>,
    pub right_title: Option<Line<'a>>,
    pub bottom_right: Option<Line<'a>>,
    pub border_style: Style,
    pub bg: Style,
    pub rounded: bool,
    pub focused: bool,
    pub inset_x: u16,
}

pub(crate) struct Panel;
impl Panel {
    pub fn paint_chrome(
        outer: Rect,
        spec: ChromePanelSpec<'_>,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> PanelLayout {
        let outer = outer.intersection(buf.area);
        let ascii = theme.tier() == Tier::T0;
        let mut block = Self::bordered(ascii, spec.focused)
            .border_style(spec.border_style)
            .padding(ratatui_widgets::block::Padding::horizontal(
                spec.inset_x.min(2),
            ));
        if spec.rounded && !ascii {
            block = block.border_type(BorderType::Rounded);
        }
        let inner = block.inner(outer);
        fill(outer, spec.bg, buf);
        block.render(outer, buf);
        if outer.width > 4 && outer.height > 1 {
            let start = outer.x + 2;
            let end = outer.right() - 2;
            let mut right = |line: Line<'_>, y| {
                let x = end.saturating_sub(cells(line.width())).max(start);
                buf.set_line(x, y, &line, end - x);
                x.saturating_sub(1)
            };
            if let Some(line) = spec.bottom_right {
                right(line, outer.bottom() - 1);
            }
            let limit = spec.right_title.map_or(end, |line| right(line, outer.y));
            buf.set_line(
                start,
                outer.y,
                &spec.left_title,
                limit.saturating_sub(start),
            );
        }
        PanelLayout { outer, inner }
    }
}

#[cfg(test)]
mod chrome_tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    #[test]
    fn chrome_titles_and_frames() {
        for (tier, rounded, corner, h) in [
            (Tier::T3, true, "╭", "─"),
            (Tier::T3, false, "┌", "─"),
            (Tier::T0, true, "+", "="),
        ] {
            let t = Theme::new(PaletteName::RosePine, tier);
            let area = Rect::new(1, 2, 30, 6);
            let mut b = Buffer::empty(area);
            let spec = ChromePanelSpec {
                left_title: "Left".into(),
                right_title: Some("Right".into()),
                bottom_right: Some("Help".into()),
                border_style: t.dim(),
                bg: t.panel(),
                rounded,
                focused: true,
                inset_x: 2,
            };
            assert_eq!(
                Panel::paint_chrome(area, spec, &t, &mut b).inner,
                Rect::new(4, 3, 24, 4)
            );
            for (p, s) in [
                ((1, 2), corner),
                ((2, 2), h),
                ((3, 2), "L"),
                ((24, 2), "R"),
                ((25, 7), "H"),
            ] {
                assert_eq!(b[p].symbol(), s);
            }
        }
    }
}
impl Panel {
    fn bordered(ascii: bool, focused: bool) -> Block<'static> {
        let mut block = Block::bordered();
        if ascii {
            let h = if focused { "=" } else { "-" };
            block = block.border_set(Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: h,
                horizontal_bottom: h,
            });
        }
        block
    }
    pub fn paint_plain(area: Rect, ascii: bool, theme: &Theme, buf: &mut Buffer) -> Rect {
        use ratatui_widgets::block::Padding;
        let block = Self::bordered(ascii, false).padding(Padding::horizontal(1));
        let inner = block.inner(area);
        fill(area, theme.panel(), buf);
        block.render(area, buf);
        inner
    }
    pub fn layout(outer: Rect, min_content_width: u16) -> PanelLayout {
        let pad = match outer.width {
            20.. => 2,
            10.. => 1,
            _ => 0,
        };
        let inset = pad.min(outer.width.saturating_sub(min_content_width) / 2);
        PanelLayout {
            outer,
            inner: Rect::new(
                outer.x + inset,
                outer.y + outer.height.min(1),
                outer.width.saturating_sub(inset * 2),
                outer.height.saturating_sub(2),
            ),
        }
    }
    pub fn paint(outer: Rect, title: &str, focused: bool, theme: &Theme, buf: &mut Buffer) -> Rect {
        Self::paint_spec(
            outer,
            PanelSpec {
                title,
                focused,
                min_content_width: 0,
            },
            theme,
            buf,
        )
        .inner
    }
    pub fn paint_spec(
        outer: Rect,
        spec: PanelSpec<'_>,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> PanelLayout {
        let outer = outer.intersection(buf.area);
        let s = SystemStyle(theme);
        let focused = spec.focused;
        let mut block = Self::bordered(s.mono(), focused).border_style(s.panel_border(focused));
        if !s.mono() {
            block = block.border_type(BorderType::Rounded);
        }
        if outer.width > 4 && !spec.title.is_empty() {
            let title = wrap::truncate_tail(spec.title, usize::from(outer.width - 4), s.tier());
            block = block.title(Line::styled(format!(" {title} "), s.panel_title(focused)));
        }
        fill(outer, s.base().patch(theme.panel_body(focused)), buf);
        block.render(outer, buf);
        Self::layout(outer, spec.min_content_width)
    }
}

pub(crate) struct PanelGroup;
impl PanelGroup {
    /// Each pair is (minimum, growth weight). Preserve order under compression.
    pub fn split_horizontal(area: Rect, specs: &[(u16, u16)], gap: u16) -> Vec<Rect> {
        let min: usize = specs.iter().map(|s| usize::from(s.0)).sum();
        let slots = specs.len().saturating_sub(1);
        let gap = if min + slots * usize::from(gap) <= usize::from(area.width) {
            gap
        } else {
            0
        };
        let budget = area.width - cells(slots) * gap;
        let mut x = area.x;
        widths(budget, specs)
            .into_iter()
            .map(|width| {
                let r = Rect { x, width, ..area };
                x = x.saturating_add(width).saturating_add(gap);
                r
            })
            .collect()
    }
}
/// Cumulative shares avoid rounding loss. Under pressure scale minima instead.
pub(super) fn widths(budget: u16, specs: &[(u16, u16)]) -> Vec<u16> {
    let min: u64 = specs.iter().map(|s| u64::from(s.0)).sum();
    let weight: u64 = specs.iter().map(|s| u64::from(s.1)).sum();
    let shrink = min > u64::from(budget);
    let extra = if shrink { budget } else { budget - min as u16 };
    let total = if shrink {
        min
    } else if weight == 0 {
        specs.len() as u64
    } else {
        weight
    };
    let (mut sum, mut assigned) = (0u64, 0);
    specs
        .iter()
        .map(|&(m, w)| {
            sum += if shrink {
                u64::from(m)
            } else if weight == 0 {
                1
            } else {
                u64::from(w)
            };
            let end = (sum * u64::from(extra) / total) as u16;
            let share = end - assigned;
            assigned = end;
            if shrink { share } else { m + share }
        })
        .collect()
}

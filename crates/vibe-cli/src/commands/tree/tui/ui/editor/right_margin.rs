//! A single-column overview of the viewport and marked lines.
#![deny(unsafe_code)]

use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier};

use crate::commands::tree::tui::theme::{Role, Theme, Tier};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RightMarginMode {
    Off,
    Overview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MarginMarker {
    pub(crate) line: usize,
    pub(crate) role: Role,
}

pub(crate) trait RightMarginProvider: Send + Sync {
    fn width(&self, theme: &Theme) -> u16;

    #[allow(clippy::too_many_arguments)]
    fn render_column(
        &self,
        area: Rect,
        total_rows: usize,
        scroll_top: usize,
        viewport_rows: usize,
        markers: &[MarginMarker],
        theme: &Theme,
        buf: &mut Buffer,
    );
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OverviewRulerMargin {
    pub(crate) mode: RightMarginMode,
}

impl RightMarginProvider for OverviewRulerMargin {
    fn width(&self, _theme: &Theme) -> u16 {
        u16::from(self.mode == RightMarginMode::Overview)
    }

    fn render_column(
        &self,
        area: Rect,
        total_rows: usize,
        scroll_top: usize,
        viewport_rows: usize,
        markers: &[MarginMarker],
        theme: &Theme,
        buf: &mut Buffer,
    ) {
        if self.mode == RightMarginMode::Off || area.width == 0 || area.height == 0 {
            return;
        }
        let (track, thumb, marker) = if theme.tier() == Tier::T0 {
            ("|", "#", "*")
        } else {
            ("│", "█", "▪")
        };
        // Round the bottom edge up so even a short viewport stays visible.
        let total = total_rows.max(1) as u128;
        let scaled = |row: usize| (row as u128).min(total) * u128::from(area.height);
        let start = (scaled(scroll_top) / total) as u16;
        let end = if viewport_rows == 0 {
            start
        } else {
            scaled(scroll_top.saturating_add(viewport_rows)).div_ceil(total) as u16
        };
        let on_thumb = |offset: u16| total_rows > viewport_rows && (start..end).contains(&offset);
        for offset in 0..area.height {
            let cell = &mut buf[(area.x, area.y + offset)];
            cell.reset();
            if on_thumb(offset) {
                cell.set_symbol(thumb).set_style(theme.dim());
            } else {
                cell.set_symbol(track).set_style(theme.dim());
            }
        }
        for m in markers {
            let line = m.line.min(total_rows.saturating_sub(1));
            let offset = (scaled(line) / total) as u16;
            let cell = &mut buf[(area.x, area.y + offset)];
            cell.set_fg(theme.color(m.role));
            if !on_thumb(offset) {
                cell.set_symbol(marker);
            } else if theme.tier() == Tier::T0 {
                cell.modifier.insert(Modifier::REVERSED);
            }
        }
    }
}

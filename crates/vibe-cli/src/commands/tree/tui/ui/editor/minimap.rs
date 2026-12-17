//! Bounded document sampling for the editor's right margin.
#![deny(unsafe_code)]

use super::{MarginMarker, OverviewRulerMargin, RightMarginMode, RightMarginProvider};
use crate::commands::tree::tui::theme::{Role, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ropey::Rope;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MinimapStyle {
    Off,
    Overview,
    HalfBlock,
    #[default]
    Braille,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MinimapWidth {
    Narrow,
    #[default]
    Normal,
    Wide,
}

impl MinimapWidth {
    pub(crate) fn cols(self) -> u16 {
        match self {
            Self::Narrow => 6,
            Self::Normal => 10,
            Self::Wide => 14,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MinimapCapabilities {
    pub(crate) area_width: u16,
    pub(crate) supports_braille: bool,
    pub(crate) tier: Tier,
}

impl Default for MinimapCapabilities {
    fn default() -> Self {
        Self {
            area_width: 120,
            supports_braille: true,
            tier: Tier::T3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MinimapConfig {
    pub(crate) style: MinimapStyle,
    pub(crate) width: MinimapWidth,
    pub(crate) visible: bool,
    pub(crate) capabilities: MinimapCapabilities,
}

impl Default for MinimapConfig {
    fn default() -> Self {
        Self {
            style: MinimapStyle::default(),
            width: MinimapWidth::default(),
            visible: true,
            capabilities: MinimapCapabilities::default(),
        }
    }
}

pub(crate) fn effective_minimap_style(
    requested: MinimapStyle,
    caps: MinimapCapabilities,
) -> MinimapStyle {
    match requested {
        MinimapStyle::Off => MinimapStyle::Off,
        _ if caps.tier == Tier::T0 || caps.area_width < 110 => MinimapStyle::Overview,
        MinimapStyle::Braille if !caps.supports_braille => MinimapStyle::HalfBlock,
        other => other,
    }
}

pub(crate) struct MinimapProvider {
    rope: Rope,
    config: MinimapConfig,
}

impl MinimapProvider {
    pub(crate) fn new(rope: Rope, config: MinimapConfig) -> Self {
        Self { rope, config }
    }
    pub(crate) fn set_rope(&mut self, rope: Rope) {
        self.rope = rope;
    }
    pub(crate) fn config(&self) -> MinimapConfig {
        self.config
    }
    pub(crate) fn set_config(&mut self, config: MinimapConfig) {
        self.config = config;
    }

    fn style(&self, theme: &Theme) -> MinimapStyle {
        if !self.config.visible {
            return MinimapStyle::Off;
        }
        effective_minimap_style(
            self.config.style,
            MinimapCapabilities {
                tier: theme.tier(),
                ..self.config.capabilities
            },
        )
    }

    pub(crate) fn row_for_click(&self, click_y: u16, area: Rect, total_rows: usize) -> usize {
        let last = area.height.saturating_sub(1);
        let offset = click_y.saturating_sub(area.y).min(last);
        (u128::from(offset) * total_rows.saturating_sub(1) as u128 / u128::from(last.max(1)))
            as usize
    }

    fn sample(&self, masks: &mut [u8], first: usize, samples: usize, braille: bool) {
        const MINIMAP_SOURCE_COLS: usize = 120;
        const TAB_WIDTH: usize = 4;
        const DOTS: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];
        let lines = self.rope.len_lines();
        let buckets = if braille { 2 } else { 1 };
        let total_buckets = masks.len() * buckets;
        masks.fill(0);
        for (dy, dots) in DOTS.iter().take(if braille { 4 } else { 2 }).enumerate() {
            // Compress long documents, but never repeat lines to fill empty space.
            let index = first + dy;
            if index >= lines {
                break;
            }
            let line =
                (index as u128 * (lines.max(samples) - 1) as u128 / (samples - 1) as u128) as usize;
            let mut col = 0;
            for ch in self.rope.line(line).chars() {
                if col >= MINIMAP_SOURCE_COLS {
                    break;
                }
                if ch == '\t' {
                    col += TAB_WIDTH - col % TAB_WIDTH;
                    continue;
                }
                if !ch.is_whitespace() {
                    let bucket = col * total_buckets / MINIMAP_SOURCE_COLS;
                    masks[bucket / buckets] |= if braille { dots[bucket % 2] } else { 1 << dy };
                }
                col += 1;
            }
        }
    }
}

impl RightMarginProvider for MinimapProvider {
    fn width(&self, theme: &Theme) -> u16 {
        match self.style(theme) {
            MinimapStyle::Off => 0,
            MinimapStyle::Overview => 1,
            _ => self.config.width.cols(),
        }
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
        if area.width == 0 || area.height == 0 {
            return;
        }
        let braille = match self.style(theme) {
            MinimapStyle::Off => return,
            MinimapStyle::Overview => {
                return OverviewRulerMargin {
                    mode: RightMarginMode::Overview,
                }
                .render_column(
                    area,
                    total_rows,
                    scroll_top,
                    viewport_rows,
                    markers,
                    theme,
                    buf,
                );
            }
            MinimapStyle::Braille => true,
            MinimapStyle::HalfBlock => false,
        };
        let stride = if braille { 4 } else { 2 };
        let samples = usize::from(area.height) * stride;
        let used = self.rope.len_lines().min(samples).div_ceil(stride);
        let scale = |row: usize| row.min(total_rows) as u128 * used as u128;
        let total = total_rows.max(1) as u128;
        let start = scale(scroll_top) / total;
        let end = scale(scroll_top.saturating_add(viewport_rows)).div_ceil(total);
        let mut masks = vec![0; usize::from(area.width)];
        for y in 0..area.height {
            self.sample(&mut masks, usize::from(y) * stride, samples, braille);
            let mut style = theme.dim();
            if total_rows > viewport_rows
                && viewport_rows != 0
                && (start..end).contains(&u128::from(y))
            {
                style = style.bg(theme.color(Role::Surface1));
            }
            for (x, &mask) in masks.iter().enumerate() {
                let glyph = if mask == 0 {
                    ' '
                } else if braille {
                    char::from_u32(0x2800 + u32::from(mask)).expect("eight-bit braille mask")
                } else {
                    [' ', '▀', '▄', '█'][usize::from(mask)]
                };
                let cell = &mut buf[(area.x + x as u16, area.y + y)];
                cell.reset();
                cell.set_char(glyph).set_style(style);
            }
        }
        for marker in markers {
            let line = marker.line.min(total_rows.saturating_sub(1));
            let y = (scale(line) / total) as u16;
            buf[(area.right() - 1, area.y + y)]
                .set_char('▪')
                .set_fg(theme.color(marker.role));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;

    #[test]
    fn compact_rows_do_not_stretch_or_leave_a_thumb() {
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let area = Rect::new(1, 2, 2, 8);
        let mut buf = Buffer::empty(area);
        for (style, indent, first, second) in [
            (MinimapStyle::HalfBlock, 60, "▀", "▀"),
            (MinimapStyle::Braille, 30, "⠕", " "),
            (MinimapStyle::Overview, 1, "│", "│"),
        ] {
            let map = MinimapProvider::new(
                Rope::from_str(&format!("x\n{}x\nx", " ".repeat(indent))),
                MinimapConfig {
                    style,
                    ..Default::default()
                },
            );
            map.render_column(area, 3, 0, 8, &[], &theme, &mut buf);
            assert_eq!(buf[(1, 2)].symbol(), first);
            assert_eq!(buf[(1, 3)].symbol(), second);
            assert_eq!(
                buf[(1, 9)].symbol(),
                if style == MinimapStyle::Overview {
                    "│"
                } else {
                    " "
                }
            );
        }
    }
}

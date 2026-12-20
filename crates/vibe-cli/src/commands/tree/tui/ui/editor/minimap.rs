#![deny(unsafe_code)]
//! Bounded document sampling for the editor's right margin.

use super::{MarginMarker, OverviewRulerMargin, RightMarginMode, RightMarginProvider};
use crate::commands::tree::tui::theme::{Role, SyntaxToken, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ropey::Rope;
use std::sync::Arc;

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

pub(crate) const SEGMENTS: usize = 14;
pub(crate) const SOURCE_COLS: usize = 120;
pub(crate) type SegmentRow = [Option<SyntaxToken>; SEGMENTS];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MinimapTokenColors {
    pub(crate) lines: usize,
    pub(crate) buckets: Vec<SegmentRow>,
    pub(crate) exact: std::collections::BTreeMap<usize, SegmentRow>,
}

impl MinimapTokenColors {
    #[cfg(test)]
    pub(crate) fn from_line_tokens(tokens: Vec<Option<SyntaxToken>>) -> Self {
        Self {
            lines: tokens.len(),
            buckets: tokens.into_iter().map(|t| [t; SEGMENTS]).collect(),
            ..Self::default()
        }
    }

    pub(crate) fn segments(&self, line: usize) -> SegmentRow {
        if line >= self.lines {
            return [None; SEGMENTS];
        }
        self.exact
            .get(&line)
            .copied()
            .unwrap_or_else(|| self.buckets[line * self.buckets.len() / self.lines])
    }

    #[cfg(test)]
    pub(crate) fn token_for_line(&self, line: usize) -> Option<SyntaxToken> {
        self.segments(line).into_iter().flatten().next()
    }
}

pub(crate) fn build_search_marker_bins(
    hit_lines: &[usize],
    active_line: Option<usize>,
    total_rows: usize,
    height: u16,
) -> Vec<MarginMarker> {
    if height == 0 || total_rows == 0 || hit_lines.is_empty() {
        return Vec::new();
    }
    let bin = |line: usize| {
        (line.min(total_rows - 1) as u128 * u128::from(height) / total_rows as u128) as usize
    };
    let mut bins = vec![None; usize::from(height)];
    for &line in hit_lines {
        bins[bin(line)].get_or_insert(MarginMarker {
            kind: crate::commands::tree::tui::ui::editor::right_margin::MarkKind::Match,
            line,
            role: Role::Gold,
        });
    }
    if let Some(line) = active_line {
        bins[bin(line)] = Some(MarginMarker {
            kind: crate::commands::tree::tui::ui::editor::right_margin::MarkKind::Match,
            line,
            role: Role::Selection,
        });
    }
    bins.into_iter().flatten().collect()
}

const DOTS: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];

// Each occupied source line votes once, even if it sets both Braille dots.
fn dominant_token(
    mask: u8,
    braille: bool,
    mut tokens: [Option<SyntaxToken>; 4],
) -> Option<SyntaxToken> {
    for (dy, token) in tokens.iter_mut().enumerate() {
        let bits = if braille {
            DOTS[dy][0] | DOTS[dy][1]
        } else {
            1 << dy
        };
        if mask & bits == 0 {
            *token = None;
        }
    }
    // max_by_key takes the last equal maximum, so visit the top line last.
    tokens.into_iter().rev().flatten().max_by_key(|token| {
        tokens
            .iter()
            .flatten()
            .filter(|other| *other == token)
            .count()
    })
}

pub(crate) struct MinimapProvider {
    syntax_tokens: Option<Arc<MinimapTokenColors>>,
    rope: Rope,
    config: MinimapConfig,
}

impl MinimapProvider {
    pub(crate) fn new(rope: Rope, config: MinimapConfig) -> Self {
        Self {
            rope,
            config,
            syntax_tokens: None,
        }
    }
    pub(crate) fn with_syntax_tokens(mut self, tokens: Arc<MinimapTokenColors>) -> Self {
        self.syntax_tokens = Some(tokens);
        self
    }
    pub(crate) fn set_rope(&mut self, rope: Rope) {
        self.rope = rope;
        self.syntax_tokens = None;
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

    fn sample(
        &self,
        masks: &mut [u8],
        first: usize,
        samples: usize,
        braille: bool,
    ) -> [SegmentRow; 4] {
        const TAB_WIDTH: usize = 4;
        let mut tokens = [[None; SEGMENTS]; 4];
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
            if let Some(snapshot) = &self.syntax_tokens {
                tokens[dy] = snapshot.segments(line);
            }
            let mut col = 0;
            for ch in self.rope.line(line).chars() {
                if col >= SOURCE_COLS {
                    break;
                }
                if ch == '\t' {
                    col += TAB_WIDTH - col % TAB_WIDTH;
                    continue;
                }
                if !ch.is_whitespace() {
                    let bucket = col * total_buckets / SOURCE_COLS;
                    masks[bucket / buckets] |= if braille { dots[bucket % 2] } else { 1 << dy };
                }
                col += 1;
            }
        }
        tokens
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
            let tokens = self.sample(&mut masks, usize::from(y) * stride, samples, braille);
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
                if mask != 0
                    && self.syntax_tokens.is_some()
                    && let Some(token) = dominant_token(
                        mask,
                        braille,
                        tokens.map(|row| row[(2 * x + 1) * SEGMENTS / (2 * masks.len())]),
                    )
                {
                    cell.set_fg(
                        theme
                            .syntax_style(token)
                            .fg
                            .unwrap_or_else(|| theme.color(Role::Muted)),
                    );
                }
            }
        }
        for marker in markers {
            let line = marker.line.min(total_rows.saturating_sub(1));
            let y = (scale(line) / total) as u16;
            buf[(area.right() - 1, area.y + y)].set_char('▪').set_fg(
                if marker.role == Role::Selection {
                    theme
                        .cursor_active()
                        .bg
                        .unwrap_or_else(|| theme.color(marker.role))
                } else {
                    theme.color(marker.role)
                },
            );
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

#[cfg(test)]
#[path = "minimap_syntax_tests.rs"]
mod minimap_syntax_tests;

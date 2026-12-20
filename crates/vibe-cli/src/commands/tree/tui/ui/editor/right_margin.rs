#![deny(unsafe_code)]
//! A single-column overview of the viewport and marked lines.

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
    pub kind: MarkKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MarkKind {
    ProblemError,
    ProblemWarning,
    Bookmark,
    Comment,
    Change,
    Match,
    Todo,
    Fold,
}
impl MarkKind {
    pub fn glyph(self, ascii: bool) -> &'static str {
        use MarkKind::*;
        match self {
            ProblemError => "X",
            ProblemWarning => "!",
            Bookmark => "@",
            Comment if ascii => "\"",
            Comment => "†",
            Change => "~",
            Match => "*",
            Todo => "t",
            Fold => ">",
        }
    }
}
impl MarginMarker {
    pub fn new(line: usize, role: Role, kind: MarkKind) -> Self {
        Self { line, role, kind }
    }
}
pub(crate) fn collapsed_width(right_panel_open: bool) -> u16 {
    if right_panel_open {
        1
    } else {
        super::minimap::MinimapWidth::default().cols()
    }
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
        self.render_with_navigation(
            area,
            total_rows,
            scroll_top,
            viewport_rows,
            markers,
            theme,
            buf,
            None,
            false,
        )
    }
}
impl OverviewRulerMargin {
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_navigation(
        &self,
        area: Rect,
        total_rows: usize,
        scroll_top: usize,
        viewport_rows: usize,
        markers: &[MarginMarker],
        theme: &Theme,
        buf: &mut Buffer,
        active_nav_kind: Option<MarkKind>,
        ambiguous_width_wide: bool,
    ) {
        if self.mode == RightMarginMode::Off || area.width == 0 || area.height == 0 {
            return;
        }
        let (track, thumb) = if theme.tier() == Tier::T0 {
            ("|", "#")
        } else {
            ("│", "█")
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
        let mut best = vec![None; usize::from(area.height)];
        for m in markers {
            let line = m.line.min(total_rows.saturating_sub(1));
            let offset = (scaled(line) / total) as u16;
            let rank = (Some(m.kind) != active_nav_kind, m.kind);
            let prev = &mut best[usize::from(offset)];
            if prev.is_some_and(|p| p <= rank) {
                continue;
            }
            *prev = Some(rank);
            let cell = &mut buf[(area.x, area.y + offset)];
            cell.set_fg(theme.color(m.role));
            if !on_thumb(offset) || m.kind != MarkKind::Match || active_nav_kind.is_some() {
                cell.set_symbol(
                    m.kind
                        .glyph(theme.tier() == Tier::T0 || ambiguous_width_wide),
                );
            } else {
                cell.set_symbol(thumb);
            }
            if on_thumb(offset) && theme.tier() == Tier::T0 {
                cell.modifier.insert(Modifier::REVERSED);
            }
        }
    }
}
#[test]
fn right_margin_priority() {
    use crate::commands::tree::tui::theme::PaletteName;
    use MarkKind::*;
    let area = Rect::new(0, 0, 1, 1);
    let mut buf = Buffer::empty(area);
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let r = OverviewRulerMargin {
        mode: RightMarginMode::Overview,
    };
    let m = [ProblemError, Bookmark, Comment].map(|k| MarginMarker::new(0, Role::Accent, k));
    for (nav, glyph) in [(None, "X"), (Some(Comment), "\"")] {
        r.render_with_navigation(area, 1, 0, 1, &m, &t, &mut buf, nav, false);
        assert_eq!(buf[(0, 0)].symbol(), glyph);
    }
}

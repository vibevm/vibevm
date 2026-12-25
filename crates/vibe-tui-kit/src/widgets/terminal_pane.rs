use super::*;

/// One printable grapheme. Return None for blank or continuation cells.
#[derive(Clone, Copy, Debug)]
pub struct GridCell<'a> {
    pub symbol: &'a str,
    /// Includes RGB and indexed foreground/background colors.
    pub style: Style,
    pub hyperlink: Option<&'a str>,
}

pub trait CellGridView {
    fn columns(&self) -> u16;
    fn rows(&self) -> usize;
    fn cell(&self, column: u16, row: usize) -> Option<GridCell<'_>>;
    fn cursor(&self) -> Option<(u16, usize)> {
        None
    }
    /// First source column and row (including any history).
    fn scroll_offset(&self) -> (u16, usize) {
        (0, 0)
    }
    /// Center the visible grid without stretching it.
    fn fixed_size(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
pub struct TerminalPane<'a> {
    pub tier: UiTier,
    pub grid: &'a dyn CellGridView,
}

impl<'a> TerminalPane<'a> {
    pub fn viewport(&self, a: Rect) -> Rect {
        let (left, top) = self.grid.scroll_offset();
        let w = a.width.min(self.grid.columns().saturating_sub(left));
        let h = self.grid.rows().saturating_sub(top).min(a.height as usize) as u16;
        if self.grid.fixed_size() {
            centered(a, w, h)
        } else {
            Rect::new(a.x, a.y, w, h)
        }
    }

    /// Link targets stay out of terminal output; forward visible hit boxes to the router.
    pub fn render_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        mut link: impl FnMut(Rect, &'a str),
    ) {
        let a = area.intersection(buf.area);
        fill(buf, a, UiTokens::for_tier(self.tier).wallpaper);
        let view = self.viewport(a);
        let (left, top) = self.grid.scroll_offset();
        let cursor = self.grid.cursor();
        for dy in 0..view.height {
            let y = view.y + dy;
            let row = top + dy as usize;
            let mut dx = 0;
            while dx < view.width {
                let col = left + dx;
                let cell = self.grid.cell(col, row).unwrap_or(GridCell {
                    symbol: " ",
                    style: Style::default(),
                    hyperlink: None,
                });
                let w = width(cell.symbol);
                if w == 0 || w > view.width - dx || cell.symbol.chars().any(char::is_control) {
                    dx += 1;
                    continue;
                }
                let rect = Rect::new(view.x + dx, y, w, 1);
                let mut style = match self.tier {
                    UiTier::T3 => cell.style,
                    UiTier::T0 => Style::default().add_modifier(cell.style.add_modifier),
                };
                if let Some(url) = cell.hyperlink {
                    style = style.add_modifier(Modifier::UNDERLINED);
                    link(rect, url);
                }
                if cursor == Some((col, row)) {
                    style = if style.add_modifier.contains(Modifier::REVERSED) {
                        style.remove_modifier(Modifier::REVERSED)
                    } else {
                        style.add_modifier(Modifier::REVERSED)
                    };
                }
                fill(buf, rect, Style::default());
                label(buf, rect, cell.symbol, style);
                dx += w;
            }
        }
    }
}
impl Widget for TerminalPane<'_> {
    fn render(self, a: Rect, b: &mut Buffer) {
        self.render_with_hits(a, b, |_, _| {});
    }
}

#![deny(unsafe_code)]
use super::{
    contribution::{CaretContext, EditorShellContribution, ExtraLineMark, WrapPolicy},
    glyphs::ChromeGlyphs,
    marks::Mark,
    sheet::{MarginCells, SheetPlan},
};
use crate::commands::tree::tui::{settings::page_prefs::SpecialChars, theme::Theme};
use ratatui_core::buffer::Buffer;
use std::ops::Range;

pub(crate) struct Decorations {
    focus: Option<Range<usize>>,
    extra: Vec<ExtraLineMark>,
    special: SpecialChars,
    g: ChromeGlyphs,
    code_line: Option<usize>,
}
impl Decorations {
    pub fn new(
        editor: &dyn EditorShellContribution,
        line: usize,
        zen: bool,
        special: SpecialChars,
        g: ChromeGlyphs,
    ) -> Self {
        Self {
            focus: if zen {
                editor.focus_region(CaretContext {
                    line,
                    ..Default::default()
                })
            } else {
                None
            },
            extra: editor.extra_marks(),
            special,
            g,
            code_line: matches!(editor.wrap_policy(), WrapPolicy::Code { .. }).then_some(line),
        }
    }
}
pub(crate) struct PageRow {
    pub number: Option<usize>,
    pub line: usize,
    pub continued: bool,
    pub code: bool,
    pub grid: bool,
    pub left: bool,
    pub right: bool,
}
impl PageRow {
    pub fn paint(
        self,
        plan: SheetPlan,
        y: u16,
        d: &Decorations,
        buf: &mut Buffer,
        t: &Theme,
        changes: Option<&dyn super::change_lane::ChangeProvider>,
    ) {
        let area = plan.text;
        let cells = MarginCells::new(&plan);
        if let Some(number) = self.number
            && plan.gutter.width >= 3
        {
            let digits = if plan.lanes.change {
                usize::from(plan.lanes.line_number_digits.min(plan.gutter.width - 1))
            } else {
                usize::from(plan.gutter.width) - 2
            };
            buf.set_stringn(
                plan.gutter.x + 1,
                y,
                format!("{number:>digits$}"),
                digits,
                t.chrome_subtext_on(t.page()),
            );
        }
        let code = self.code || d.code_line == Some(self.line);
        if self.continued && Mark::Continuation.visible(d.special, code) && area.x > plan.page.x {
            let (glyph, ink) = if d.g.mono {
                (
                    d.g.continuation,
                    t.page_mark()
                        .add_modifier(ratatui_core::style::Modifier::REVERSED),
                )
            } else {
                ("↪", t.page_mark())
            };
            buf.set_stringn(cells.wrap.unwrap_or(area.x - 1), y, glyph, 1, ink);
        }
        if self.left && (self.grid || area.x > plan.page.x) {
            buf.set_stringn(
                cells
                    .scroll_left
                    .unwrap_or(area.x.saturating_sub(1).max(plan.page.x)),
                y,
                d.g.overflow_left,
                1,
                t.page_mark(),
            );
        }
        if self.right && (self.grid || area.right() < plan.page.right()) {
            buf.set_stringn(
                cells
                    .scroll_right
                    .unwrap_or(area.right().min(plan.page.right() - 1)),
                y,
                d.g.overflow_right,
                1,
                t.page_mark(),
            );
        }
        if !self.continued
            && let Some(x) = cells.comment
            && let Some(mark) = d
                .extra
                .iter()
                .find(|m| m.line == self.line && m.mark.visible(d.special, code))
            && let Some(glyph) = mark.mark.glyph(d.g)
        {
            let mut ink = t.page_mark();
            if glyph.reversed {
                ink = ink.add_modifier(ratatui_core::style::Modifier::REVERSED);
            }
            buf.set_stringn(x, y, glyph.text, 1, ink);
        }
        if !self.continued
            && let Some(provider) = changes
        {
            super::change_lane::paint_column(buf, plan, [(y, self.line)], provider, t);
        }
        if d.focus.as_ref().is_some_and(|r| !r.contains(&self.line)) {
            for x in area.x..area.right() {
                let cell = &mut buf[(x, y)];
                if cell.symbol() != " "
                    && Some(cell.fg) != t.bidi_warning_style().fg
                    && Some(cell.fg) != t.page_mark().fg
                {
                    cell.fg = t.color(crate::commands::tree::tui::theme::Role::Subtext);
                }
            }
        }
    }
}

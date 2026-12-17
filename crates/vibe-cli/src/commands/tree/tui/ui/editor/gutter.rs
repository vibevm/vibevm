//! Line numbers for the first visual row of each document line.
#![deny(unsafe_code)]

use std::fmt::Write;

use ratatui_core::style::Style;

use super::projection::VirtualRow;
use crate::commands::tree::tui::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineNumberMode {
    Off,
    Absolute,
    Relative,
}

pub(crate) trait GutterProvider: Send + Sync {
    fn width(&self, total_doc_lines: usize, theme: &Theme) -> u16;
    fn format_row(
        &self,
        row: &VirtualRow,
        wrap_subrow: usize,
        cursor_line: Option<usize>,
        total_doc_lines: usize,
        theme: &Theme,
        out: &mut String,
    ) -> Style;
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LineNumberGutter {
    pub(crate) mode: LineNumberMode,
}

impl GutterProvider for LineNumberGutter {
    fn width(&self, total_doc_lines: usize, _theme: &Theme) -> u16 {
        if self.mode == LineNumberMode::Off {
            return 0;
        }
        let digits = total_doc_lines.max(1).ilog10() as u16 + 1;
        digits.max(3) + 1
    }

    fn format_row(
        &self,
        row: &VirtualRow,
        wrap_subrow: usize,
        cursor_line: Option<usize>,
        total_doc_lines: usize,
        theme: &Theme,
        out: &mut String,
    ) -> Style {
        out.clear();
        let width = usize::from(self.width(total_doc_lines, theme));
        if width == 0 {
            return theme.dim();
        }
        let (VirtualRow::DocLine(line), 0) = (row, wrap_subrow) else {
            out.extend(std::iter::repeat_n(' ', width));
            return theme.dim();
        };
        let current = cursor_line == Some(*line);
        let number = match (self.mode, cursor_line) {
            (LineNumberMode::Relative, Some(cursor)) if !current => cursor.abs_diff(*line),
            _ => line + 1,
        };
        let col_w = width - 1;
        write!(out, "{number:>col_w$} ").expect("writing to String cannot fail");
        if current { theme.text() } else { theme.dim() }
    }
}

#![deny(unsafe_code)]
use super::ShellMark;
use std::{collections::VecDeque, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
    pub strike: bool,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub continuation: bool,
    pub style: Style,
    pub link: Option<Arc<str>>,
}
impl Cell {
    pub(super) fn width(&self) -> usize {
        self.text.width().clamp(1, 2)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowMark {
    pub col: usize,
    pub mark: ShellMark,
}
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub marks: Vec<RowMark>,
    pub cells: Vec<Cell>,
    pub wrapped: bool,
    pub(super) image: Option<(u64, u16)>,
}
impl Row {
    pub(super) fn clear(&mut self, mut a: usize, mut b: usize) {
        if self.cells.get(a).is_some_and(|c| c.continuation) {
            a = a.saturating_sub(1)
        }
        if self.cells.get(b).is_some_and(|c| c.continuation) {
            b += 1
        }
        let end = b.min(self.cells.len());
        if a < end {
            self.cells[a..end].fill(Cell::default())
        }
        if end == self.cells.len() {
            self.cells.truncate(a);
            self.wrapped = false
        }
    }
    fn place(&mut self, x: usize, c: Cell) -> usize {
        let end = x + c.width();
        self.clear(x, end);
        if self.cells.len() < end {
            self.cells.resize(end, Cell::default())
        }
        if end > x + 1 {
            self.cells[x + 1] = Cell {
                continuation: true,
                text: String::new(),
                ..c.clone()
            }
        }
        self.cells[x] = c;
        end
    }
    fn chars(&self) -> usize {
        self.cells
            .iter()
            .filter(|c| !c.continuation)
            .map(|c| c.text.chars().count().max(1))
            .sum()
    }
    fn text(&self) -> String {
        self.cells
            .iter()
            .filter(|c| !c.continuation)
            .map(|c| if c.text.is_empty() { " " } else { &c.text })
            .collect()
    }
}
#[derive(Clone, Debug)]
pub struct Grid {
    pub rows: Vec<Row>,
    pub history: VecDeque<Row>,
    pub cols: usize,
    pub x: usize,
    pub y: usize,
    pub(super) saved: (usize, usize, Style),
    pub(super) top: usize,
    pub(super) bottom: usize,
    pub(super) limit: usize,
    backlog_chars: usize,
    // Distance above the viewport when reflow pushes a saved cursor into history.
    pub(super) saved_back: usize,
    pub(super) keyboard: Vec<u16>,
    pub(super) style: Style,
}
impl Grid {
    pub(super) fn new(cols: usize, height: usize, limit: usize) -> Self {
        Self {
            cols,
            rows: vec![Row::default(); height],
            history: VecDeque::new(),
            x: 0,
            y: 0,
            saved: (0, 0, Style::default()),
            top: 0,
            bottom: height - 1,
            limit,
            backlog_chars: 0,
            saved_back: 0,
            keyboard: vec![0],
            style: Style::default(),
        }
    }
    pub fn viewport(&self, scroll: usize) -> std::borrow::Cow<'_, Self> {
        if scroll == 0 {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut view = Self::new(self.cols, self.rows.len(), 0);
        view.rows = self
            .history
            .iter()
            .chain(&self.rows)
            .skip(self.history.len().saturating_sub(scroll))
            .take(self.rows.len())
            .cloned()
            .collect();
        std::borrow::Cow::Owned(view)
    }
    pub fn flags(&self) -> u16 {
        *self.keyboard.last().unwrap_or(&0)
    }
    pub fn clean_copy(&self) -> String {
        let mut out = String::new();
        for row in self.history.iter().chain(&self.rows) {
            let text = row.text();
            if row.wrapped {
                out.push_str(&text)
            } else {
                out.push_str(text.trim_end_matches(' '));
                out.push('\n')
            }
        }
        out.trim_end_matches('\n').to_string()
    }
    pub fn screen_copy(&self, trim: bool) -> String {
        let rows: Vec<_> = self.rows.iter().map(Row::text).collect();
        let n = if trim {
            rows.iter()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.len() - s.trim_start_matches(' ').len())
                .min()
                .unwrap_or(0)
        } else {
            0
        };
        rows.iter()
            .map(|s| s.get(n..).unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub(super) fn save(&mut self) {
        self.saved_back = 0;
        self.saved = (self.x, self.y, self.style)
    }
    pub(super) fn restore(&mut self) {
        self.x = self.saved.0.min(self.cols);
        self.y = self.saved.1.min(self.rows.len() - 1);
        self.style = self.saved.2
    }
    pub fn backlog_char_cap(&self) -> usize {
        self.limit.saturating_mul(120).max(2_097_152)
    }
    pub(super) fn recount_history(&mut self) {
        self.backlog_chars = self.history.iter().map(Row::chars).sum();
        self.trim_history();
    }
    pub(super) fn trim_history(&mut self) {
        while self.history.len() > self.limit || self.backlog_chars > self.backlog_char_cap() {
            let Some(row) = self.history.pop_front() else {
                break;
            };
            self.backlog_chars -= row.chars();
        }
        self.saved_back = self.saved_back.min(self.history.len());
    }
    pub(super) fn scroll(&mut self, reverse: bool) {
        if reverse {
            self.rows.remove(self.bottom);
            self.rows.insert(self.top, Row::default())
        } else {
            let full_screen = self.top == 0 && self.bottom + 1 == self.rows.len();
            let row = self.rows.remove(self.top);
            if full_screen && self.limit > 0 {
                self.backlog_chars += row.chars();
                self.history.push_back(row);
                self.trim_history();
            }
            self.rows.insert(self.bottom, Row::default())
        }
    }
    pub(super) fn newline(&mut self) {
        if self.y == self.bottom {
            self.scroll(false)
        } else {
            self.y = (self.y + 1).min(self.rows.len() - 1)
        }
    }
    pub(super) fn put(&mut self, c: char, link: Option<Arc<str>>) {
        let row = &mut self.rows[self.y];
        let mut prev = self.x.saturating_sub(1);
        if row.cells.get(prev).is_some_and(|p| p.continuation) {
            prev = prev.saturating_sub(1)
        }
        if self.x > 0
            && !c.is_ascii()
            && let Some(p) = row.cells.get(prev)
            && !p.text.is_empty()
        {
            let mut combined = p.clone();
            combined.text.push(c);
            if combined.text.graphemes(true).count() == 1 {
                if combined.text.len() > 128 {
                    return;
                }
                if prev + combined.width() > self.cols {
                    row.clear(prev, self.cols);
                    row.wrapped = true;
                    self.newline();
                    prev = 0;
                }
                self.x = self.rows[self.y].place(prev, combined);
                return;
            }
        }
        let cell = Cell {
            text: c.to_string(),
            link,
            style: self.style,
            continuation: false,
        };
        if self.x + cell.width() > self.cols {
            row.wrapped = true;
            self.newline();
            self.x = 0
        }
        self.x = self.rows[self.y].place(self.x, cell);
    }
    pub(super) fn erase(&mut self, screen: bool, n: usize) {
        let x = self.x.min(self.cols - 1);
        match n {
            0 => {
                self.rows[self.y].clear(x, self.cols);
                if screen {
                    self.rows[self.y + 1..].fill(Row::default())
                }
            }
            1 => {
                self.rows[self.y].clear(0, x + 1);
                if screen {
                    self.rows[..self.y].fill(Row::default())
                }
            }
            2 if screen => self.rows.fill(Row::default()),
            2 => self.rows[self.y] = Row::default(),
            3 if screen => {
                self.history.clear();
                self.recount_history();
            }
            _ => (),
        }
    }
}

#[test]
fn backlog_evicts_oldest_by_characters_not_bytes() {
    let mut grid = Grid::new(8, 1, 10_000);
    for n in [1, grid.backlog_char_cap()] {
        grid.rows[0].cells.push(Cell {
            text: "я".repeat(n),
            ..Default::default()
        });
        grid.scroll(false);
    }
    assert_eq!(grid.history.len(), 1);
    assert_eq!(grid.backlog_chars, grid.backlog_char_cap());
}

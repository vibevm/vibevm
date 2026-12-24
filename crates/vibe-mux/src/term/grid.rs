#![deny(unsafe_code)]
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
    fn width(&self) -> usize {
        self.text.width().clamp(1, 2)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub wrapped: bool,
    pub(super) image: Option<(u64, u16)>,
}
impl Row {
    fn clear(&mut self, mut a: usize, mut b: usize) {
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
    limit: usize,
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
        self.saved = (self.x, self.y, self.style)
    }
    pub(super) fn restore(&mut self) {
        self.x = self.saved.0.min(self.cols);
        self.y = self.saved.1.min(self.rows.len() - 1);
        self.style = self.saved.2
    }
    pub(super) fn scroll(&mut self, reverse: bool) {
        if reverse {
            self.rows.remove(self.bottom);
            self.rows.insert(self.top, Row::default())
        } else {
            let full_screen = self.top == 0 && self.bottom + 1 == self.rows.len();
            let row = self.rows.remove(self.top);
            if full_screen && self.limit > 0 {
                self.history.push_back(row);
                if self.history.len() > self.limit {
                    self.history.pop_front();
                }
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
                if combined.text.len() <= 128 && prev + combined.width() <= self.cols {
                    self.x = row.place(prev, combined)
                }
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
            3 if screen => self.history.clear(),
            _ => (),
        }
    }
    pub(super) fn resize(&mut self, cols: usize, height: usize, pull: bool) {
        let mut all = std::mem::take(&mut self.history);
        let cursor = all.len() + self.y;
        let old_history = all.len();
        all.extend(std::mem::take(&mut self.rows));
        if pull && cols != self.cols {
            let mut packed = VecDeque::new();
            let mut line = Row::default();
            let mut pos = None;
            for (i, mut row) in all.into_iter().enumerate() {
                if i == cursor && row.cells.len() < self.x {
                    row.cells.resize(self.x, Cell::default())
                }
                for (j, cell) in row.cells.into_iter().enumerate() {
                    if cell.continuation {
                        continue;
                    }
                    let mut x = line.cells.len();
                    if x + cell.width() > cols {
                        line.wrapped = true;
                        packed.push_back(std::mem::take(&mut line));
                        x = 0
                    }
                    if i == cursor && j == self.x {
                        pos = Some((packed.len(), x))
                    }
                    line.place(x, cell);
                }
                if i == cursor && pos.is_none() {
                    pos = Some((packed.len(), line.cells.len()))
                }
                if !row.wrapped {
                    packed.push_back(std::mem::take(&mut line))
                }
            }
            if !line.cells.is_empty() {
                packed.push_back(line)
            }
            let (y, x) = pos.unwrap_or_default();
            self.x = x;
            self.y = y;
            all = packed;
        } else {
            if cols != self.cols {
                for row in &mut all {
                    // Rows are sparse; clear also removes a split wide glyph.
                    row.clear(cols, row.cells.len());
                    row.wrapped = false;
                }
                self.x = self.x.min(cols.saturating_sub(1));
            }
            self.y = cursor
        }
        while all.len() > height
            && all.len() > self.y + 1
            && all.back().is_some_and(|r| r.cells.is_empty())
        {
            all.pop_back();
        }
        let mut split = all.len().saturating_sub(height);
        if !pull {
            split = split.max(old_history)
        }
        self.rows = all.split_off(split).into();
        self.rows.resize(height, Row::default());
        self.y = self.y.saturating_sub(split).min(height - 1);
        all.drain(..all.len().saturating_sub(self.limit));
        self.history = all;
        self.cols = cols;
        self.top = 0;
        self.bottom = height - 1;
    }
}

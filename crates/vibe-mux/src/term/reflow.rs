#![deny(unsafe_code)]
use super::{Grid, Row};
use std::collections::VecDeque;

#[derive(Clone, Copy, Default)]
struct Position {
    x: usize,
    y: usize,
}

// Record the destination of every source column (including wide tails) in
// one physical row at a time. The insertion point after the last cell stays
// on that row, even when it is exactly at the pending-wrap margin.
fn pack(rows: VecDeque<Row>, cols: usize, cursors: &mut [Position]) -> VecDeque<Row> {
    let mut out = VecDeque::new();
    let mut positions = Vec::new();
    let mut new_line = true;
    let source = cursors.to_vec();
    for (i, row) in rows.into_iter().enumerate() {
        if new_line {
            out.push_back(Row::default());
        }
        new_line = !row.wrapped;
        positions.clear();
        for cell in row.cells {
            if !cell.continuation && out.back().unwrap().cells.len() + cell.width() > cols {
                out.back_mut().unwrap().wrapped = true;
                out.push_back(Row::default());
            }
            let y = out.len() - 1;
            let cells = &mut out[y].cells;
            positions.push(Position { x: cells.len(), y });
            cells.push(cell);
        }
        let y = out.len() - 1;
        out[y].wrapped = row.wrapped;
        let end = out[y].cells.len();
        let locate = |col: usize| {
            positions.get(col).copied().unwrap_or_else(|| Position {
                y,
                // A tab or cursor move can point into sparse space. Never
                // synthesize cells or extra wraps just to reach that column.
                x: end + (col - positions.len()),
            })
        };
        for (src, dst) in source.iter().zip(cursors.iter_mut()) {
            if src.y == i {
                *dst = locate(src.x);
                dst.x = dst.x.min(cols);
            }
        }
        for mut mark in row.marks {
            let pos = locate(mark.col);
            mark.col = pos.x;
            out[pos.y].marks.push(mark);
        }
        if let Some((id, col)) = row.image {
            let pos = locate(usize::from(col));
            // Only the latest image is addressable when two rows merge.
            if out[pos.y].image.is_none_or(|(old, _)| old < id) {
                out[pos.y].image = Some((id, pos.x as u16));
            }
        }
    }
    out
}

impl Grid {
    pub(super) fn resize(&mut self, cols: usize, height: usize, pull: bool) {
        let mut history = std::mem::take(&mut self.history);
        let mut live = std::mem::take(&mut self.rows);
        let mut active = Position {
            x: self.x,
            y: self.y,
        };
        let mut saved = Position {
            x: self.saved.0,
            y: self.saved.1,
        };
        let mut floor = 0;
        if !pull && cols != self.cols {
            // ConPTY redraws only the live screen. Its scrollback remains
            // ours, including any soft wrap at the history/screen boundary.
            history = pack(history, cols, &mut []);
            for row in &mut live {
                row.clear(cols, row.cells.len());
                row.wrapped = false;
            }
            active.x = active.x.min(cols - 1);
            saved.x = saved.x.min(cols - 1);
        }
        if !pull {
            floor = history.len();
        }
        active.y += history.len();
        saved.y = (saved.y + history.len()).saturating_sub(self.saved_back);
        let mut all = history;
        all.extend(live);
        if pull && cols != self.cols {
            let mut cursors = [active, saved];
            all = pack(all, cols, &mut cursors);
            [active, saved] = cursors;
        }
        while all.len() > height
            && all.len() > active.y + 1
            && all.back().is_some_and(|r| {
                r.cells.is_empty() && r.marks.is_empty() && r.image.is_none() && !r.wrapped
            })
        {
            all.pop_back();
        }
        let split = all.len().saturating_sub(height).max(floor);
        self.rows = all.split_off(split).into();
        self.rows.resize(height, Row::default());
        self.x = active.x;
        self.y = active.y.saturating_sub(split).min(height - 1);
        self.saved.0 = saved.x;
        self.saved.1 = saved.y.saturating_sub(split).min(height - 1);
        self.saved_back = split.saturating_sub(saved.y).min(self.limit);
        all.drain(..all.len().saturating_sub(self.limit));
        self.history = all;
        self.recount_history();
        self.cols = cols;
        self.top = 0;
        self.bottom = height - 1;
    }
}

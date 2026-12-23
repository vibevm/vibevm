#![deny(unsafe_code)]
use super::{Cell, Grid};
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct Pacer {
    last: Option<Instant>,
    next: usize,
}
impl Pacer {
    pub fn tick(&mut self, now: Instant, panes: usize, focus: usize) -> Vec<(usize, usize)> {
        if focus >= panes
            || self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(33))
        {
            return vec![];
        }
        self.last = Some(now);
        if panes == 1 {
            return vec![(focus, 3300)];
        }
        self.next %= panes;
        if self.next == focus {
            self.next = (self.next + 1) % panes
        }
        let bg = self.next;
        self.next += 1;
        vec![(focus, 2400), (bg, 900)]
    }
}
#[derive(Default)]
pub struct Diff {
    written: Vec<Option<Cell>>,
    width: usize,
    partial: Option<(usize, Cell, Vec<u8>)>,
}
impl Diff {
    /// Encoder emits a self-contained cursor-positioned run. Only a started run survives a short write.
    pub fn flush(
        &mut self,
        grid: &Grid,
        mut budget: usize,
        out: &mut impl Write,
        encode: impl Fn(usize, usize, &Cell) -> Vec<u8>,
    ) -> io::Result<usize> {
        let initial = budget;
        let size = grid.cols * grid.rows.len();
        let mut i = 0;
        while budget > 0 {
            if self.partial.is_none() {
                if self.width != grid.cols || self.written.len() != size {
                    self.width = grid.cols;
                    self.written = vec![None; size]
                }
                if i >= size {
                    break;
                }
                let (x, y) = (i % grid.cols, i / grid.cols);
                let cell = grid.rows[y].cells.get(x).cloned().unwrap_or_default();
                let index = i;
                i += 1;
                if cell.continuation {
                    self.written[index] = None;
                    continue;
                }
                if self.written[index].as_ref() == Some(&cell) {
                    continue;
                }
                let bytes = encode(x, y, &cell);
                if bytes.is_empty() {
                    continue;
                }
                self.partial = Some((index, cell, bytes));
            }
            let (index, cell, bytes) = self.partial.as_mut().unwrap();
            let len = bytes.len().min(budget);
            match out.write(&bytes[..len]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    budget -= n;
                    bytes.drain(..n);
                    if bytes.is_empty() {
                        self.written[*index] = Some(cell.clone());
                        self.partial = None
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        Ok(initial - budget)
    }
}

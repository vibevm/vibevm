use super::{GridSlot, GridSpec};
use crate::wm::Size;

impl GridSpec {
    pub fn is_cuttable(&self) -> bool {
        self.tmux_layout(Size {
            cols: 120,
            rows: 80,
        })
        .is_some()
    }

    /// Pane numbers are zero-based slot indices. Reserve one separator cell
    /// immediately before every shared edge, including nested cuts.
    pub fn tmux_layout(&self, size: Size) -> Option<String> {
        if !self.valid() || self.slots.len() > usize::from(self.cols) * usize::from(self.rows) {
            return None;
        }
        let root = GridSlot::new(0, 0, self.cols, self.rows);
        let body = self.encode(root, (0..self.slots.len()).collect(), size)?;
        let sum = body
            .bytes()
            .fold(0u16, |acc, b| acc.rotate_right(1).wrapping_add(b.into()));
        Some(format!("{sum:04x},{body}"))
    }
    fn encode(&self, r: GridSlot, ids: Vec<usize>, size: Size) -> Option<String> {
        let span = |start: u8, len: u8, count: u8, total: u16| {
            let edge = |i: u8| u32::from(i) * (u32::from(total) + 1) / u32::from(count);
            let x = edge(start);
            let width = edge(start + len).checked_sub(x + 1)?;
            (width > 0).then_some((x, width))
        };
        let (x, w) = span(r.col, r.col_span, self.cols, size.cols)?;
        let (y, h) = span(r.row, r.row_span, self.rows, size.rows)?;
        let prefix = format!("{w}x{h},{x},{y}");
        match ids.as_slice() {
            [] => return None,
            &[i] => {
                let s = &self.slots[i];
                // Containment follows from the partition; matching spans rule out holes.
                return (s.col_span == r.col_span && s.row_span == r.row_span)
                    .then(|| format!("{prefix},{i}"));
            }
            _ => {}
        }
        // A full cut crossing no slot is safe: any other valid slicing tree
        // restricts to a slicing tree on each side of this line.
        for across in [true, false] {
            let bounds = |s: &GridSlot| {
                if across {
                    (s.col, s.col_span)
                } else {
                    (s.row, s.row_span)
                }
            };
            let (origin, len) = bounds(&r);
            for cut in origin + 1..origin + len {
                if ids.iter().any(|&i| {
                    let (a, b) = bounds(&self.slots[i]);
                    a < cut && a + b > cut
                }) {
                    continue;
                }
                let (left, right) = ids
                    .into_iter()
                    .partition(|&i| bounds(&self.slots[i]).0 < cut);
                let (mut a, mut b) = (r.clone(), r);
                let (open, close) = if across {
                    a.col_span = cut - origin;
                    b.col = cut;
                    b.col_span = origin + len - cut;
                    ('{', '}')
                } else {
                    a.row_span = cut - origin;
                    b.row = cut;
                    b.row_span = origin + len - cut;
                    ('[', ']')
                };
                let first = self.encode(a, left, size)?;
                let second = self.encode(b, right, size)?;
                return Some(format!("{prefix}{open}{first},{second}{close}"));
            }
        }
        None
    }
}

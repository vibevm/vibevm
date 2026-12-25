//! Free rectangles on a rational grid. Slot indices are stable across focus changes.
use super::{DesktopMode, Rect, WindowPlacement, WmPolicy};
use serde::{Deserialize, Serialize};
mod tmux;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridSpec {
    pub id: String,
    pub name: String,
    pub cols: u8,
    pub rows: u8,
    pub slots: Vec<GridSlot>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridSlot {
    pub col: u8,
    pub row: u8,
    pub col_span: u8,
    pub row_span: u8,
    pub z_order: i32,
    pub fill_order: u32,
    pub cwd: Option<String>,
    pub start_cmd: Option<String>,
    pub color: Option<String>,
}
impl GridSlot {
    pub fn new(col: u8, row: u8, col_span: u8, row_span: u8) -> Self {
        Self {
            col,
            row,
            col_span,
            row_span,
            ..Self::default()
        }
    }
}
impl GridSpec {
    pub fn valid(&self) -> bool {
        (1..=12).contains(&self.cols)
            && (1..=8).contains(&self.rows)
            && self.slots.iter().all(|s| {
                s.col_span > 0
                    && s.row_span > 0
                    && s.col.saturating_add(s.col_span) <= self.cols
                    && s.row.saturating_add(s.row_span) <= self.rows
            })
    }
    pub fn to_vmx1(&self) -> Option<String> {
        if !self.valid() {
            return None;
        }
        Some(format!("vmx1:{}", serde_json::to_string(self).ok()?))
    }
    pub fn from_vmx1(input: &str) -> Option<Self> {
        let spec: Self = serde_json::from_str(input.strip_prefix("vmx1:")?).ok()?;
        spec.valid().then_some(spec)
    }
    /// Round shared boundaries, not independent widths, so adjacent slots meet.
    fn project(&self, s: &GridSlot, area: Rect) -> Rect {
        let span = |start: u8, len: u8, count: u8, total: u16| {
            let edge = |i: u8| (u32::from(i) * u32::from(total) / u32::from(count)) as u16;
            (edge(start), edge(start + len) - edge(start))
        };
        let (x, w) = span(s.col, s.col_span, self.cols, area.width);
        let (y, h) = span(s.row, s.row_span, self.rows, area.height);
        Rect::new(area.x.saturating_add(x), area.y.saturating_add(y), w, h)
    }
}

pub struct GridPolicy<Id = u64> {
    pub spec: GridSpec,
    pub windows: Vec<Option<Id>>,
    pub focused: Option<Id>,
}
impl<Id: Copy + Eq> GridPolicy<Id> {
    pub fn new(spec: GridSpec, ids: &[Id]) -> Option<Self> {
        if !spec.valid() || ids.len() > spec.slots.len() {
            return None;
        }
        let mut order: Vec<_> = (0..spec.slots.len()).collect();
        order.sort_by_key(|&i| spec.slots[i].fill_order);
        let mut windows = vec![None; order.len()];
        for (i, &id) in order.into_iter().zip(ids) {
            windows[i] = Some(id);
        }
        Some(Self {
            spec,
            windows,
            focused: None,
        })
    }
}
impl<Id: Copy + Eq> WmPolicy<Id> for GridPolicy<Id> {
    fn mode(&self) -> DesktopMode {
        DesktopMode::Grid
    }
    fn arrange(&self, area: Rect) -> Option<Vec<WindowPlacement<Id>>> {
        if !self.spec.valid() || self.windows.len() != self.spec.slots.len() {
            return None;
        }
        let mut out = Vec::new();
        for (s, id) in self.spec.slots.iter().zip(&self.windows) {
            let Some(id) = *id else { continue };
            let rect = self.spec.project(s, area);
            if rect.width > 0 && rect.height > 0 {
                out.push(WindowPlacement {
                    id,
                    rect,
                    z_order: if Some(id) == self.focused {
                        i32::MAX
                    } else {
                        s.z_order
                    },
                    floating: false,
                    minimized: false,
                });
            }
        }
        out.sort_by_key(|p| (p.z_order, Some(p.id) == self.focused));
        Some(out)
    }
}

pub const PRESETS: [&str; 5] = [
    "even-horizontal",
    "even-vertical",
    "main-horizontal",
    "main-vertical",
    "tiled",
];
impl GridSpec {
    pub fn preset(name: &str, n: u8) -> Option<Self> {
        if n == 0 || n > 96 || !PRESETS.contains(&name) {
            return None;
        }
        let (cols, rows, mut slots) = match name {
            _ if n == 1 => (1, 1, vec![GridSlot::new(0, 0, 1, 1)]),
            "even-horizontal" => (n, 1, (0..n).map(|i| GridSlot::new(i, 0, 1, 1)).collect()),
            "even-vertical" => (1, n, (0..n).map(|i| GridSlot::new(0, i, 1, 1)).collect()),
            "main-horizontal" => {
                let mut v = vec![GridSlot::new(0, 0, n - 1, 2)];
                v.extend((0..n - 1).map(|i| GridSlot::new(i, 2, 1, 1)));
                (n - 1, 3, v)
            }
            "main-vertical" => {
                let mut v = vec![GridSlot::new(0, 0, 2, n - 1)];
                v.extend((0..n - 1).map(|i| GridSlot::new(2, i, 1, 1)));
                (3, n - 1, v)
            }
            "tiled" => {
                let cols = (1u8..=12).find(|&c| c * c >= n && n.div_ceil(c) <= 8)?;
                let rows = n.div_ceil(cols);
                let v = (0..n)
                    .map(|i| {
                        GridSlot::new(
                            i % cols,
                            i / cols,
                            if i == n - 1 { cols - i % cols } else { 1 },
                            1,
                        )
                    })
                    .collect();
                (cols, rows, v)
            }
            _ => return None,
        };
        for (i, s) in slots.iter_mut().enumerate() {
            s.fill_order = i as u32;
        }
        let spec = Self {
            id: name.into(),
            name: name.into(),
            cols,
            rows,
            slots,
        };
        spec.valid().then_some(spec)
    }
}

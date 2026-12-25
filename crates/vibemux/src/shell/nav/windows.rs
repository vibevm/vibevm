//! Page-local jump keys stay bound to the cards actually on screen.
use super::desktops::View;
use crate::{
    compositor::{LayerSurface, SurfaceSnapshot, thumbnail_surface},
    input::{KeyCode as K, KeyEvent, KeyEventKind},
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier, widgets::Widget};
use vibe_mux::protocol::{SessionId, WindowId};
use vibe_tui_kit::widgets::{CellGridView, GridCell, ModalFrame, TerminalPane};

#[derive(Clone, Copy)]
pub struct WindowCard<'a> {
    pub id: WindowId,
    pub title: &'a str,
    pub minimized: bool,
    pub snapshot: &'a SurfaceSnapshot,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavIntent {
    Dismiss,
    Activate { window: WindowId, restore: bool },
    Session(SessionId),
    Desktop(SessionId, usize),
    NewDesktop(SessionId),
}
impl WindowCard<'_> {
    pub(super) fn activate(&self) -> NavIntent {
        NavIntent::Activate {
            window: self.id,
            restore: self.minimized,
        }
    }
}
struct Mini(Buffer);
impl CellGridView for Mini {
    fn columns(&self) -> u16 {
        self.0.area.width
    }
    fn rows(&self) -> usize {
        self.0.area.height.into()
    }
    fn cell(&self, column: u16, row: usize) -> Option<GridCell<'_>> {
        let c = &self.0[(column, row as u16)];
        Some(GridCell {
            symbol: c.symbol(),
            style: c.style(),
            hyperlink: None,
        })
    }
}
impl View {
    pub(super) fn card(
        self,
        b: &mut Buffer,
        r: Rect,
        title: &str,
        selected: bool,
        source: &Buffer,
    ) {
        let inner = ModalFrame {
            tier: self.tier,
            title,
        }
        .render_inner(r, b);
        let mini = Mini(thumbnail_surface(source, inner.width, inner.height));
        TerminalPane {
            tier: self.tier,
            grid: &mini,
        }
        .render(inner, b);
        if selected {
            b.set_style(
                Rect::new(r.x, r.y, r.width, 1),
                self.tokens().selection.add_modifier(Modifier::REVERSED),
            );
        }
    }
}
const HINTS: &[u8] = b"asdfghjklqwertyuiopzxcvbnm";
pub(super) struct Grid {
    area: Rect,
    pub(super) cols: usize,
    rows: usize,
}
impl Grid {
    pub(super) fn new(view: View, top: u16, n: usize) -> Self {
        let area = Rect::new(
            1,
            top,
            view.width.saturating_sub(2),
            view.height.saturating_sub(top + 2),
        );
        let cols = (view.width as usize / 26).clamp(1, 5).min(n.max(1));
        let rows = n
            .div_ceil(cols)
            .clamp(1, (area.height as usize / 7).clamp(1, 5));
        Self { area, cols, rows }
    }
    fn start(&self, index: usize) -> usize {
        let size = self.cols * self.rows;
        index / size * size
    }
    pub(super) fn step(&self, k: K, index: usize, n: usize) -> Option<usize> {
        let stride = self.cols;
        Some(
            match k {
                K::Left => index.saturating_sub(1),
                K::Right => index + 1,
                K::Up => index.saturating_sub(stride),
                K::Down => index + stride,
                K::PageDown => index + stride * self.rows,
                K::PageUp => index.saturating_sub(stride * self.rows),
                _ => return None,
            }
            .min(n.saturating_sub(1)),
        )
    }
    pub(super) fn draw(
        &self,
        v: View,
        b: &mut Buffer,
        items: &[WindowCard<'_>],
        index: Option<usize>,
        hints: bool,
    ) {
        let start = self.start(index.unwrap_or_default());
        let w = self.area.width / self.cols as u16;
        let h = self.area.height / self.rows as u16;
        if w < 4 || h < 3 {
            return;
        }
        if items.is_empty() {
            v.label(
                b,
                self.area,
                v.lang.tr("No windows", "Нет окон"),
                v.tokens().launcher,
            );
        }
        for (i, item) in items
            .iter()
            .skip(start)
            .take(self.cols * self.rows)
            .enumerate()
        {
            let x = self.area.x + (i % self.cols) as u16 * w;
            let y = self.area.y + (i / self.cols) as u16 * h;
            let badge = if item.minimized {
                v.lang.tr("[Dock] ", "[Док] ")
            } else {
                ""
            };
            let prefix = if hints { "    " } else { " " };
            let title = format!("{prefix}{badge}{} ", item.title);
            v.card(
                b,
                Rect::new(x, y, w - 1, h - 1),
                &title,
                index == Some(start + i),
                item.snapshot,
            );
            if hints {
                v.label(
                    b,
                    Rect::new(x + 1, y, 3, 1),
                    &format!(" {} ", HINTS[i] as char),
                    v.tokens().key_tip.add_modifier(Modifier::BOLD),
                );
            }
        }
    }
}
#[derive(Default)]
pub struct AllWindows {
    query: String,
    editing: bool,
    index: usize,
}
impl AllWindows {
    fn filtered<'a>(&self, items: &[WindowCard<'a>]) -> Vec<WindowCard<'a>> {
        let q = self.query.to_lowercase();
        items
            .iter()
            .copied()
            .filter(|w| q.is_empty() || w.title.to_lowercase().contains(&q))
            .collect()
    }
    pub fn key(&mut self, v: View, items: &[WindowCard<'_>], key: KeyEvent) -> Option<NavIntent> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let list = self.filtered(items);
        let grid = Grid::new(v, 4, list.len());
        self.index = self.index.min(list.len().saturating_sub(1));
        if let Some(i) = grid.step(key.code, self.index, list.len()) {
            self.index = i;
            return None;
        }
        match key.code {
            K::Esc if self.editing => {
                self.editing = false;
                self.query.clear();
                self.index = 0;
            }
            K::Esc => return Some(NavIntent::Dismiss),
            K::Enter => return list.get(self.index).map(WindowCard::activate),
            K::Char('/') if !self.editing => self.editing = true,
            K::Backspace => {
                self.query.pop();
                self.index = 0;
            }
            K::Char(c) if !c.is_control() => {
                if !self.editing
                    && let Some(i) = HINTS.iter().position(|&b| b as char == c)
                    && i < grid.cols * grid.rows
                    && let Some(item) = list.get(grid.start(self.index) + i)
                {
                    return Some(item.activate());
                }
                self.editing = true;
                self.query.push(c);
                self.index = 0;
            }
            _ => {}
        }
        None
    }
    pub fn render(&self, v: View, items: &[WindowCard<'_>]) -> LayerSurface {
        let list = self.filtered(items);
        let index = self.index.min(list.len().saturating_sub(1));
        let mut layer = v.frame(4, v.lang.tr("All windows", "Все окна"));
        let b = &mut layer.cells;
        let cursor = if self.editing { "_" } else { "" };
        let filter = format!(
            "/ {}: {}{cursor}    {}/{}",
            v.lang.tr("Filter", "Фильтр"),
            self.query,
            usize::from(!list.is_empty()) + index,
            list.len()
        );
        v.row(b, 2, &filter, v.tokens().search);
        Grid::new(v, 4, list.len()).draw(v, b, &list, Some(index), !self.editing);
        layer
    }
}

#![deny(unsafe_code)]
//! Page-local jump keys stay bound to the cards actually on screen.
use super::desktops::View;
use crate::{
    compositor::{LayerSurface, SurfaceSnapshot},
    input::{KeyCode as K, KeyEvent, KeyEventKind},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
    text::Line,
};
use vibe_mux::protocol::{SessionId, WindowId};
use vibe_tui_kit::{UiLang, theme::palette::*};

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
    ScopeAll(bool),
    Move(WindowId),
    Link(WindowId),
    Search,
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
/// Display data kept separate from frozen snapshots and activation ids.
#[derive(Default, Clone, Copy)]
pub struct Info<'a> {
    pub icon: &'a str,
    pub path: &'a str,
    pub status: &'a str,
    pub desktop: Option<(usize, &'a str)>,
    pub layout: Option<&'a str>,
    pub desktop_mark: Option<(&'a str, Color)>,
    pub mark: Option<(&'a str, Color)>,
}
pub type Details<'a> = dyn Fn(WindowId) -> Info<'a> + 'a;
impl Info<'_> {
    pub(super) fn symbol(&self) -> &str {
        if self.icon.is_empty() {
            "▸"
        } else {
            self.icon
        }
    }
    pub(super) fn subtitle(&self) -> String {
        [self.path, self.status]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}
const RU: &str = "абвгдежзийклмнопрстуфхцчшщ";
const HINTS: &[u8] = b"asdfghjklqwertyuiopzxcvbnm";
pub(super) struct Grid {
    area: Rect,
    pub(super) cols: usize,
    rows: usize,
}
impl Grid {
    pub(super) fn new(view: View, top: u16, n: usize) -> Self {
        let area = Rect::new(
            2,
            top,
            view.width.saturating_sub(3),
            view.height
                .saturating_sub(top + if top == 4 { 1 } else { 2 }),
        );
        let max_cols = (view.width as usize / 26).clamp(1, 5);
        let cols = if n == 4 && top == 4 {
            2
        } else {
            max_cols.min(n.max(1))
        };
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
        details: &Details<'_>,
    ) {
        let start = self.start(index.unwrap_or_default());
        let gap = if self.area.y == 4 { 2 } else { 1 };
        let w = ((self.area.width + gap - 1) / self.cols as u16).saturating_sub(gap);
        let step = self.area.height / self.rows as u16;
        let extra = self.area.height % self.rows as u16;
        if w < 10 || step < 4 {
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
            let row = (i / self.cols) as u16;
            let x = self.area.x + (i % self.cols) as u16 * (w + gap);
            let y = self.area.y + row * step + row.min(extra);
            let h = step + u16::from(row < extra) - 1;
            let sel = index == Some(start + i);
            let bg = if sel { SEL } else { CARD };
            v.panel(
                b,
                Rect::new(x, y, w, h),
                if sel { ACC } else { FAINT },
                bg,
                sel,
            );
            let info = details(item.id);
            let bold = |fg| v.paint(fg, bg).add_modifier(Modifier::BOLD);
            v.put(b, x + 2, y + 1, 1, info.symbol(), bold(ACC));
            let mut end = x + w - 2;
            let badge = if item.minimized {
                Some(("[Dock]", TEAL))
            } else {
                info.mark
            };
            if let Some((text, color)) = badge {
                let len = (Line::raw(text).width() as u16).min(w - 8);
                end -= len;
                v.put(b, end, y + 1, len, text, bold(color));
                end -= 1;
            }
            v.put(b, x + 4, y + 1, end - x - 4, item.title, bold(TXT));
            if h >= 4 {
                v.put(b, x + 4, y + 2, w - 6, &info.subtitle(), v.paint(DIM, bg));
            }
            if h >= 5 {
                v.put(
                    b,
                    x + 1,
                    y + 3,
                    w - 2,
                    &"─".repeat(w as usize - 2),
                    v.paint(FAINT, bg),
                );
            }
            // Preserve legibility: clip at whole glyphs instead of sampling individual letters.
            let src = item.snapshot;
            for dy in 0..src.area.height.min(h.saturating_sub(5)) {
                let mut dx = 0;
                while dx < src.area.width && dx < w - 4 {
                    let c = &src[(src.area.x + dx, src.area.y + dy)];
                    let ch = c.symbol();
                    let len = Line::raw(ch).width().max(1) as u16;
                    if dx + len > w - 4 {
                        break;
                    }
                    let fg = if c.fg == Color::Reset { TXT } else { c.fg };
                    b[(x + 2 + dx, y + 4 + dy)]
                        .set_symbol(ch)
                        .set_style(v.paint(fg, bg).add_modifier(c.modifier & Modifier::BOLD));
                    dx += len;
                }
            }
            if hints {
                let key = hint(v, i);
                v.put(
                    b,
                    x + 1,
                    y,
                    3,
                    &format!(" {key} "),
                    v.tokens().key_tip.add_modifier(Modifier::BOLD),
                );
            }
        }
    }
}
fn hint(v: View, i: usize) -> char {
    if v.lang == UiLang::Ru {
        RU.chars().nth(i).unwrap()
    } else {
        HINTS[i] as char
    }
}
#[derive(Default)]
pub struct AllWindows {
    pub(crate) query: String,
    all: bool,
    pub(crate) editing: bool,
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
            K::Tab => {
                self.all = !self.all;
                self.index = 0;
                return Some(NavIntent::ScopeAll(self.all));
            }
            K::Enter => return list.get(self.index).map(WindowCard::activate),
            K::Char('/') if !self.editing => self.editing = true,
            K::Backspace => {
                self.query.pop();
                self.index = 0;
            }
            K::Char(c) if !c.is_control() => {
                if !self.editing
                    && let Some(i) = HINTS
                        .iter()
                        .position(|&b| b as char == c)
                        .or_else(|| RU.chars().position(|r| r == c))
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
        self.render_with(v, items, &|_| Info::default())
    }
    pub fn render_with(
        &self,
        v: View,
        items: &[WindowCard<'_>],
        details: &Details<'_>,
    ) -> LayerSurface {
        let list = self.filtered(items);
        self.render_results(
            v,
            &list,
            details,
            self.editing.then_some(self.query.as_str()),
        )
    }
    /// Render a provider-supplied result page, including its current inline query.
    pub fn render_results(
        &self,
        v: View,
        list: &[WindowCard<'_>],
        details: &Details<'_>,
        query: Option<&str>,
    ) -> LayerSurface {
        let index = self.index.min(list.len().saturating_sub(1));
        let tr = |en, ru| v.lang.tr(en, ru);
        let mut layer = v.overview(
            4,
            tr("All windows", "Все окна"),
            query.unwrap_or(tr("Filter", "Фильтр")),
            query.is_some(),
        );
        let b = &mut layer.cells;
        if v.width < 30 || v.height < 8 {
            return layer;
        }
        let limit = v.search_x() - 1;
        let mut x = if v.lang == UiLang::En { 15 } else { 13 };
        if v.width >= 94
            && let Some((num, name)) = list.first().and_then(|w| details(w.id).desktop)
        {
            x = v.put(
                b,
                x,
                1,
                21,
                &format!("· {} {num} · {name}", tr("Desktop", "Стол")),
                v.paint(DIM, PANEL),
            ) + 4;
        }
        for (all, label) in [
            (false, tr(" This desktop ", " Этот стол ")),
            (true, tr(" All desktops ", " Все столы ")),
        ] {
            let style = if all == self.all {
                v.paint(BG, TEAL).add_modifier(Modifier::BOLD)
            } else {
                v.paint(DIM, CARD)
            };
            x = v.put(b, x, 1, limit.saturating_sub(x), label, style) + 1;
        }
        let grid = Grid::new(v, 4, list.len());
        let size = grid.cols * grid.rows;
        if list.len() > size {
            v.put(
                b,
                x,
                1,
                limit.saturating_sub(x),
                &format!("{}/{}", index + 1, list.len()),
                v.paint(DIM, PANEL),
            );
        }
        grid.draw(v, b, list, Some(index), true, details);
        let count = list.len().saturating_sub(grid.start(index)).min(size);
        let range = if count > 1 {
            format!("{}–{}", hint(v, 0), hint(v, count - 1))
        } else {
            hint(v, 0).to_string()
        };
        let keys = [
            (range.as_str(), tr("select", "выбрать")),
            ("↑↓←→", tr("move", "двигаться")),
            ("Enter", tr("open", "открыть")),
            (
                "Tab",
                if self.all {
                    tr("this desktop", "этот стол")
                } else {
                    tr("all desktops", "все столы")
                },
            ),
            ("Esc", tr("back", "вернуться")),
        ];
        if v.width < 90 {
            v.footer(b, &[keys[0], keys[2], keys[3], keys[4]])
        } else {
            v.footer(b, &keys)
        }
        layer
    }
}

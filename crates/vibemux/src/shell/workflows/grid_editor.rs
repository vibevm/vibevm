use super::{
    grids_gallery::{Layout, NAMES},
    slot_picker::Paint,
};
use crate::input::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers as Mods};
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_mux::wm::grid::GridSlot;
use vibe_tui_kit::{UiLang, UiTier};

type Point = (u8, u8);
#[derive(Clone, Copy)]
enum Drag {
    Draw,
    Move(Point),
    Resize(i8, i8),
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Draw,
    Move,
    Keys,
}
pub enum Effect {
    Save(Layout),
    Preview(Layout),
    Cancel,
}
pub struct Editor {
    lang: UiLang,
    layout: Layout,
    selected: usize,
    anchor: Point,
    cursor: Point,
    mode: Mode,
    drag: Option<Drag>,
    undo: Vec<Layout>,
    redo: Vec<Layout>,
    guides: bool,
}
fn region(a: Point, b: Point) -> GridSlot {
    GridSlot::new(
        a.0.min(b.0),
        a.1.min(b.1),
        a.0.abs_diff(b.0) + 1,
        a.1.abs_diff(b.1) + 1,
    )
}
fn axis(start: &mut u8, len: &mut u8, max: u8, step: i8, resize: bool) {
    if resize {
        *len = len.saturating_add_signed(step).clamp(1, max - *start)
    } else {
        *start = start.saturating_add_signed(step).min(max - *len)
    }
}
impl Editor {
    pub fn new(layout: Layout) -> Option<Self> {
        Self::new_in(layout, UiLang::Ru)
    }
    pub fn new_in(mut layout: Layout, lang: UiLang) -> Option<Self> {
        if !layout.spec.valid() {
            return None;
        }
        layout.labels.resize(layout.spec.slots.len(), String::new());
        let selected = layout.layers().pop().unwrap_or(0);
        Some(Self {
            lang,
            layout,
            selected,
            anchor: (0, 0),
            cursor: (0, 0),
            mode: Mode::Keys,
            drag: None,
            undo: vec![],
            redo: vec![],
            guides: true,
        })
    }
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn selected(&self) -> usize {
        self.selected
    }
    fn remember(&mut self) {
        self.undo.push(self.layout.clone());
        self.redo.clear();
    }
    fn clamp(&mut self) {
        let g = &self.layout.spec;
        self.selected = self.selected.min(g.slots.len().saturating_sub(1));
        self.cursor = (self.cursor.0.min(g.cols - 1), self.cursor.1.min(g.rows - 1));
        self.anchor = self.cursor;
    }
    pub fn dimensions(&mut self, cols: u8, rows: u8) -> bool {
        let mut next = self.layout.spec.clone();
        next.cols = cols;
        next.rows = rows;
        if !next.valid() {
            return false;
        }
        self.remember();
        self.layout.spec = next;
        self.clamp();
        true
    }
    pub fn inspect(
        &mut self,
        label: String,
        cwd: Option<String>,
        cmd: Option<String>,
        order: u32,
        accent: usize,
    ) {
        self.remember();
        if let Some(s) = self.layout.spec.slots.get_mut(self.selected) {
            self.layout.labels[self.selected] = label;
            s.cwd = cwd;
            s.start_cmd = cmd;
            s.fill_order = order;
            s.color = Some(NAMES[accent % 6].into());
        }
    }
    fn insert(&mut self, mut slot: GridSlot) {
        let slots = &mut self.layout.spec.slots;
        self.selected = slots.len();
        slot.z_order = slots
            .iter()
            .map(|s| s.z_order)
            .max()
            .unwrap_or(-1)
            .saturating_add(1);
        slot.fill_order = self.selected as u32;
        slots.push(slot);
        self.layout.labels.push(format!(
            "{} {}",
            self.lang.tr("Slot", "Слот"),
            self.selected + 1
        ));
    }
    fn layer(&mut self, up: bool) {
        let mut order = self.layout.layers();
        let Some(k) = order.iter().position(|i| *i == self.selected) else {
            return;
        };
        let next = if up {
            (k + 1).min(order.len() - 1)
        } else {
            k.saturating_sub(1)
        };
        order.swap(k, next);
        for (z, i) in order.into_iter().enumerate() {
            self.layout.spec.slots[i].z_order = z as i32;
        }
    }
    pub fn key(&mut self, event: KeyEvent) -> Option<Effect> {
        use KeyCode::*;
        if event.kind == KeyEventKind::Release || self.drag.is_some() {
            return None;
        }
        let shift = event.modifiers.contains(Mods::SHIFT);
        let ctrl = event.modifiers.contains(Mods::CONTROL);
        let key = match event.code {
            Char(c) => Char(c.to_ascii_lowercase()),
            k => k,
        };
        let i = self.selected;
        let n = self.layout.spec.slots.len();
        match key {
            Esc => return Some(Effect::Cancel),
            Char('s') if ctrl => return Some(Effect::Save(self.layout.clone())),
            Char('p') => return Some(Effect::Preview(self.layout.clone())),
            Char('z' | 'y') if ctrl => {
                let (src, dst) = if key == Char('y') || shift {
                    (&mut self.redo, &mut self.undo)
                } else {
                    (&mut self.undo, &mut self.redo)
                };
                if let Some(l) = src.pop() {
                    dst.push(std::mem::replace(&mut self.layout, l));
                    self.clamp();
                }
            }
            Tab if n > 0 => {
                self.selected = (i + 1) % n;
                self.mode = Mode::Move
            }
            Char('m') => self.mode = Mode::Move,
            Char('r') => self.mode = Mode::Draw,
            Left | Right | Up | Down => {
                let (dx, dy) = match key {
                    Left => (-1, 0),
                    Right => (1, 0),
                    Up => (0, -1),
                    _ => (0, 1),
                };
                let (cols, rows) = (self.layout.spec.cols, self.layout.spec.rows);
                if (self.mode == Mode::Move || ctrl) && n > 0 {
                    self.remember();
                    let s = &mut self.layout.spec.slots[i];
                    axis(&mut s.col, &mut s.col_span, cols, dx, shift);
                    axis(&mut s.row, &mut s.row_span, rows, dy, shift);
                } else {
                    self.mode = Mode::Keys;
                    self.cursor = (
                        self.cursor.0.saturating_add_signed(dx).min(cols - 1),
                        self.cursor.1.saturating_add_signed(dy).min(rows - 1),
                    );
                    if !shift {
                        self.anchor = self.cursor;
                    }
                }
            }
            Enter => {
                if self.mode != Mode::Move {
                    self.remember();
                    self.insert(region(self.anchor, self.cursor));
                    self.mode = Mode::Move;
                } else {
                    self.mode = Mode::Keys;
                    self.anchor = self.cursor;
                }
            }
            Delete | Char('[' | ']' | 's' | 'x' | 'f') if n > 0 => {
                self.remember();
                let g = &mut self.layout.spec;
                let s = &mut g.slots[i];
                match key {
                    Delete => {
                        g.slots.remove(i);
                        self.layout.labels.remove(i);
                        self.clamp();
                    }
                    Char('x') => s.col = g.cols - s.col - s.col_span,
                    Char('f') => {
                        s.col = 0;
                        s.row = 0;
                        s.col_span = g.cols;
                        s.row_span = g.rows;
                    }
                    Char('s') => {
                        let mut b = s.clone();
                        if s.col_span > 1 {
                            s.col_span /= 2;
                            b.col += s.col_span;
                            b.col_span -= s.col_span;
                        } else if s.row_span > 1 {
                            s.row_span /= 2;
                            b.row += s.row_span;
                            b.row_span -= s.row_span;
                        } else {
                            return None;
                        }
                        self.insert(b);
                    }
                    _ => self.layer(key == Char(']')),
                }
            }
            _ => {}
        }
        None
    }
    fn scale(&self, area: Rect) -> (u16, u16) {
        (
            (area.width.saturating_sub(36) / self.layout.spec.cols as u16).max(1),
            (area.height.saturating_sub(6) / self.layout.spec.rows as u16).max(1),
        )
    }
    fn cell(&self, area: Rect, x: u16, y: u16) -> Point {
        let (w, h) = self.scale(area);
        let g = &self.layout.spec;
        (
            (x.saturating_sub(2) / w).min(g.cols as u16 - 1) as u8,
            (y.saturating_sub(3) / h).min(g.rows as u16 - 1) as u8,
        )
    }
    /// Header, tool strip and inspector clicks share the keyboard operations.
    pub fn click(&mut self, area: Rect, x: u16, y: u16) -> Option<Effect> {
        use KeyCode::*;
        let i = self.selected;
        let g = &self.layout.spec;
        let key = if y == 0 {
            match x {
                40..=47 => {
                    self.dimensions(
                        g.cols.saturating_add_signed(if x < 44 { -1 } else { 1 }),
                        g.rows,
                    );
                    return None;
                }
                57..=63 => {
                    self.dimensions(
                        g.cols,
                        g.rows.saturating_add_signed(if x < 60 { -1 } else { 1 }),
                    );
                    return None;
                }
                67..=70 => {
                    return self.key(KeyEvent::new(
                        Char(if x < 69 { 'z' } else { 'y' }),
                        Mods::CONTROL,
                    ));
                }
                75..=96 => Char('p'),
                100..=107 => Esc,
                110..=119 => return Some(Effect::Save(self.layout.clone())),
                _ => return None,
            }
        } else if y == area.height.saturating_sub(2) {
            match x {
                2..=17 => Char('r'),
                18..=32 => Char('m'),
                33..=49 => Char('s'),
                50..=66 => Char('f'),
                67..=82 => Char('x'),
                83..=96 => Char(']'),
                97..=112 => Delete,
                _ => return None,
            }
        } else if x >= 89 && i < g.slots.len() {
            match y {
                16 => Char(if x < 108 { ']' } else { '[' }),
                18 if (99..111).contains(&x) => {
                    self.remember();
                    self.layout.spec.slots[i].color = Some(NAMES[((x - 99) / 2) as usize].into());
                    return None;
                }
                24..=30 => {
                    self.selected = self
                        .layout
                        .layers()
                        .into_iter()
                        .rev()
                        .nth((y - 24) as usize)?;
                    self.mode = Mode::Move;
                    return None;
                }
                10 => {
                    let mut order: Vec<_> = (0..g.slots.len()).collect();
                    order.sort_by_key(|&j| g.slots[j].fill_order);
                    let pos = order.iter().position(|&j| j == i)?;
                    let next = pos
                        .saturating_add_signed(if x < 102 { -1 } else { 1 })
                        .min(order.len() - 1);
                    order.swap(pos, next);
                    self.remember();
                    for (n, j) in order.into_iter().enumerate() {
                        self.layout.spec.slots[j].fill_order = n as u32;
                    }
                    return None;
                }
                _ => return None,
            }
        } else {
            return None;
        };
        self.key(KeyEvent::new(key, Mods::NONE))
    }
    pub fn down(&mut self, area: Rect, x: u16, y: u16, alt: bool) {
        let (w, h) = self.scale(area);
        let g = &self.layout.spec;
        if x < 2 || y < 3 || x > 2 + w * g.cols as u16 || y > 3 + h * g.rows as u16 {
            return;
        }
        let pt = self.cell(area, x, y);
        self.anchor = pt;
        self.cursor = pt;
        self.guides = !alt;
        let mut drag = Drag::Draw;
        if self.mode != Mode::Draw {
            for i in self.layout.layers().into_iter().rev() {
                let s = &g.slots[i];
                let r = project(s, w, h);
                if !r.contains((x, y).into()) {
                    continue;
                }
                self.selected = i;
                let dx = i8::from(x == r.right() - 1) - i8::from(x == r.x);
                let dy = i8::from(y == r.bottom() - 1) - i8::from(y == r.y);
                drag = if (dx, dy) == (0, 0) {
                    Drag::Move((pt.0 - s.col, pt.1 - s.row))
                } else {
                    Drag::Resize(dx, dy)
                };
                break;
            }
        }
        self.mode = if matches!(drag, Drag::Draw) {
            Mode::Draw
        } else {
            Mode::Move
        };
        self.remember();
        self.drag = Some(drag);
    }
    pub fn drag(&mut self, area: Rect, x: u16, y: u16) {
        let Some(drag) = self.drag else { return };
        let (w, h) = self.scale(area);
        self.cursor = self.cell(area, x, y);
        // Catch sibling boundaries one terminal cell before crossing them.
        if self.guides
            && let Drag::Move((dx, dy)) = drag
        {
            for (j, other) in self.layout.spec.slots.iter().enumerate() {
                if j == self.selected {
                    continue;
                }
                let a = project(other, w, h);
                for (edge, col) in [
                    (a.x, other.col),
                    (a.right() - 1, other.col + other.col_span),
                ] {
                    if x.saturating_sub(w * dx as u16).abs_diff(edge) <= 1 {
                        self.cursor.0 = col + dx;
                    }
                }
                for (edge, row) in [
                    (a.y, other.row),
                    (a.bottom() - 1, other.row + other.row_span),
                ] {
                    if y.saturating_sub(h * dy as u16).abs_diff(edge) <= 1 {
                        self.cursor.1 = row + dy;
                    }
                }
            }
        }
        let g = &mut self.layout.spec;
        let Some(s) = g.slots.get_mut(self.selected) else {
            return;
        };
        match drag {
            Drag::Draw => {}
            Drag::Move((dx, dy)) => {
                s.col = self.cursor.0.saturating_sub(dx).min(g.cols - s.col_span);
                s.row = self.cursor.1.saturating_sub(dy).min(g.rows - s.row_span);
            }
            Drag::Resize(dx, dy) => {
                let edge = |p: u16, stride: u16, max: u8| {
                    ((p + stride / 2) / stride).min(max as u16) as u8
                };
                let resize = |a: &mut u8, n: &mut u8, dir: i8, v: u8| {
                    if dir < 0 {
                        let end = *a + *n;
                        *a = v.min(end - 1);
                        *n = end - *a;
                    } else if dir > 0 {
                        *n = v.saturating_sub(*a).max(1);
                    }
                };
                resize(
                    &mut s.col,
                    &mut s.col_span,
                    dx,
                    edge(x.saturating_sub(2), w, g.cols),
                );
                resize(
                    &mut s.row,
                    &mut s.row_span,
                    dy,
                    edge(y.saturating_sub(3), h, g.rows),
                );
            }
        }
    }
    pub fn up(&mut self) {
        if matches!(self.drag.take(), Some(Drag::Draw)) {
            self.insert(region(self.anchor, self.cursor));
        }
        self.mode = Mode::Move;
        self.guides = true;
    }
    pub fn render(&self, b: &mut Buffer, tier: UiTier) {
        let (w, h) = self.scale(b.area);
        let mut p = Paint(b, tier, self.lang);
        let g = &self.layout.spec;
        let draw = self.mode == Mode::Draw;
        p.editor_bars(g, draw);
        let canvas = Rect::new(2, 3, w * g.cols as u16 + 1, h * g.rows as u16 + 1);
        p.rulers(canvas, w, h);
        let layers = self.layout.layers();
        let draft = matches!(self.drag, Some(Drag::Draw)) || self.mode == Mode::Keys;
        let mut covers: Vec<_> = layers.iter().map(|&i| project(&g.slots[i], w, h)).collect();
        if draft {
            covers.push(project(&region(self.anchor, self.cursor), w, h));
        }
        for (n, &i) in layers.iter().enumerate() {
            let r = covers[n];
            p.slot(r, &self.layout, i, i == self.selected);
            place_header(p.0, r, &self.layout.labels[i], &covers[n + 1..]);
        }
        if self.guides
            && let Some(s) = g.slots.get(self.selected)
        {
            p.guides(canvas, project(s, w, h));
        }
        if draft {
            let s = region(self.anchor, self.cursor);
            p.draft(project(&s, w, h), &s, draw);
        }
        if draw {
            // Center the caption under the right-hand stack, not across the whole desk.
            let mut region = canvas;
            if let Some(slot) = g
                .slots
                .iter()
                .find(|s| s.col + s.col_span == g.cols && s.row == 0)
            {
                region = project(slot, w, h);
                region.height = canvas.height;
            }
            p.empty_hint(region, h);
        }
        self.layout.inspector(&mut p, self.selected);
    }
}
fn project(s: &GridSlot, w: u16, h: u16) -> Rect {
    Rect::new(
        2 + w * s.col as u16,
        3 + h * s.row as u16,
        1 + w * s.col_span as u16,
        1 + h * s.row_span as u16,
    )
}

// Move the painted number and title as a unit, preserving the tier-specific styles.
fn place_header(b: &mut Buffer, r: Rect, label: &str, covers: &[Rect]) {
    if r.width < 8 || r.height < 3 || !b.area.contains((r.right() - 1, r.bottom() - 1).into()) {
        return;
    }
    let len = (5 + label.chars().count()).min(usize::from(r.width - 3)) as u16;
    let x = r.x + 2;
    let y = r.y + 1;
    let free = |x, y| {
        let row = Rect::new(x, y, len, 1);
        covers.iter().all(|c| !row.intersects(*c))
    };
    if free(x, y) {
        return;
    }
    let start = b.index_of(x, y);
    let cells = b.content[start..start + usize::from(len)].to_vec();
    let blank = b[(x - 1, y)].clone();
    b.content[start..start + usize::from(len)].fill(blank);
    for row in y..r.bottom() - 2 {
        if let Some(col) = (x..r.right() - len).find(|&col| free(col, row)) {
            let dest = b.index_of(col, row);
            b.content[dest..dest + usize::from(len)].clone_from_slice(&cells);
            break;
        }
    }
}

#[test]
fn slot_titles_clear_cursor_and_higher_slots() {
    use vibe_mux::wm::grid::GridSpec;
    let spec = GridSpec {
        id: "test".into(),
        name: "test".into(),
        cols: 12,
        rows: 6,
        slots: vec![
            GridSlot::new(0, 0, 7, 4),
            GridSlot::new(7, 3, 5, 2),
            GridSlot::new(4, 2, 4, 3),
        ],
    };
    let editor = Editor::new(Layout {
        spec,
        labels: vec!["Редактор".into(), "Логи".into(), "Notes".into()],
        tag: String::new(),
    })
    .unwrap();
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    editor.render(&mut b, UiTier::T3);
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    for label in ["Редактор", "Логи", "1×1"] {
        assert!(text.contains(label), "{label}");
    }
}

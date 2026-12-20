#![deny(unsafe_code)]
use super::{
    contribution::{RulerMarker, RulerMarkerKind as Kind},
    glyphs::ChromeGlyphs,
    sheet::{SheetPlan, SheetSpec},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::{
            TreeSettings,
            page_prefs::{PAGE_SIZE_LOCK, RulerMode, read_page_prefs},
        },
        theme::Theme,
    },
};
use Handle::*;
mod feedback;
use ratatui_core::buffer::Buffer;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DocLayoutDelta {
    pub text_width: u16,
    pub margins: [u16; 4],
    pub sheet_left_offset: i16,
    pub sheet_right_offset: i16,
}
impl DocLayoutDelta {
    pub fn from_spec(s: SheetSpec) -> Self {
        let w = s.text_width.clamp(40, 160);
        let span = w
            + s.pad_left.min(16)
            + s.pad_right.min(16)
            + s.gutter.min(200)
            + s.right_slot.min(200);
        Self {
            text_width: w,
            margins: [
                s.pad_left.min(16),
                s.pad_right.min(16),
                s.pad_top.min(4),
                s.pad_bottom.min(4),
            ],
            sheet_left_offset: if s.sheet_left_offset == 0 {
                -((span / 2) as i16)
            } else {
                s.sheet_left_offset
            },
            sheet_right_offset: if s.sheet_right_offset == 0 {
                span.div_ceil(2) as i16
            } else {
                s.sheet_right_offset
            },
        }
    }
    pub fn width(self) -> i32 {
        i32::from(self.sheet_right_offset) - i32::from(self.sheet_left_offset)
    }
    pub fn reference(self, actual: u16, l: UiLang) -> String {
        let w = self.text_width;
        let value = if actual < w {
            format!("{w} ({actual})")
        } else {
            w.to_string()
        };
        format!(
            "{value} · {} {} ({} … {:+} {})",
            l.tr("sheet", "лист"),
            self.width(),
            format!("{:+}", self.sheet_left_offset).replace('-', "−"),
            self.sheet_right_offset,
            l.tr("from center", "от центра")
        )
    }
    pub fn resize(&mut self, change: i32, side: Option<Handle>) {
        let left = match side {
            Some(LeftEdge) => change,
            Some(RightEdge) => 0,
            _ => change.div_euclid(2),
        };
        self.sheet_left_offset =
            (i32::from(self.sheet_left_offset) - left).clamp(-32767, -1) as i16;
        self.sheet_right_offset =
            (i32::from(self.sheet_right_offset) + change - left).clamp(1, 32767) as i16;
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Handle {
    LeftEdge,
    RightEdge,
    LeftMargin,
    RightMargin,
    TopMargin,
    BottomMargin,
    ListMarker,
    ListText,
    TableColumn(usize),
}
impl Handle {
    fn layout(self) -> bool {
        !matches!(self, ListMarker | ListText | TableColumn(_))
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RulerAction {
    None,
    LockedNotice,
    CommitDocLayout(DocLayoutDelta),
    AdjustListIndent { level: u16 },
    AlignTableColumn { column: usize, width: u16 },
    Cancelled,
    SizeLock(bool),
}
pub(crate) fn locked_notice(l: UiLang) -> &'static str {
    l.tr(
        "Sheet sizes are locked — Ctrl+L or Layout → Lock (F9 L L)",
        "Размеры листа закреплены — Ctrl+L или Макет → Замок (F9 Д Д)",
    )
}

pub(crate) struct RulerState {
    original: DocLayoutDelta,
    draft: DocLayoutDelta,
    locked: bool,
    focus: Option<Handle>,
    drag: Option<(u16, DocLayoutDelta)>,
    markers: Vec<RulerMarker>,
    shift: i32,
}
impl RulerState {
    pub fn new(layout: DocLayoutDelta, locked: bool) -> Self {
        Self {
            original: layout,
            draft: layout,
            locked,
            focus: None,
            drag: None,
            markers: vec![],
            shift: 0,
        }
    }
    pub fn preview(&self) -> DocLayoutDelta {
        self.draft
    }
    /// Pass the active contribution's ruler_markers(caret) on caret changes.
    pub fn refresh_markers(
        &mut self,
        source: &dyn super::contribution::EditorShellContribution,
        caret: super::contribution::CaretContext,
    ) {
        self.set_markers(source.ruler_markers(caret));
    }
    pub fn set_markers(&mut self, markers: Vec<RulerMarker>) {
        self.markers = markers;
    }
    pub fn set_locked(&mut self, locked: bool) {
        if locked && !self.locked {
            self.cancel();
        }
        self.locked = locked;
    }
    pub fn toggle_lock(&mut self, settings: &TreeSettings) -> RulerAction {
        let locked = !read_page_prefs(&settings.load()).size_lock;
        settings.set(PAGE_SIZE_LOCK, locked.into());
        self.set_locked(locked);
        RulerAction::SizeLock(locked)
    }
    fn columns(&self) -> impl Iterator<Item = u16> + '_ {
        self.markers
            .iter()
            .filter(|m| m.kind == Kind::TableColumn)
            .map(|m| m.column)
    }
    fn handles(&self) -> Vec<Handle> {
        let mut v = vec![
            LeftEdge,
            RightEdge,
            LeftMargin,
            RightMargin,
            TopMargin,
            BottomMargin,
        ];
        for (kind, h) in [(Kind::ListBullet, ListMarker), (Kind::ListText, ListText)] {
            if self.markers.iter().any(|m| m.kind == kind) {
                v.push(h)
            }
        }
        v.extend((1..=self.columns().count()).map(TableColumn));
        v
    }
    fn level(&self) -> u16 {
        let pos = self
            .markers
            .iter()
            .find(|m| m.kind == Kind::ListBullet)
            .map_or(0, |m| m.column);
        (1 + i32::from(pos) / 2 + self.shift).clamp(1, 32767) as u16
    }
    fn column_width(&self, n: usize) -> u16 {
        let prev = if n > 1 {
            self.columns().nth(n - 2).unwrap_or(0)
        } else {
            0
        };
        (i32::from(self.columns().nth(n - 1).unwrap_or(0)) - i32::from(prev) + self.shift)
            .clamp(1, 65535) as u16
    }
    pub fn status_hint(&self, l: UiLang) -> Option<String> {
        let d = self.draft;
        let w = d.text_width;
        let h = self.focus?;
        Some(match h {
            LeftEdge | RightEdge => {
                let (name, x) = if h == LeftEdge {
                    (
                        l.tr("Left sheet edge", "Левый край листа"),
                        d.sheet_left_offset,
                    )
                } else {
                    (
                        l.tr("Right sheet edge", "Правый край листа"),
                        d.sheet_right_offset,
                    )
                };
                format!(
                    "{name}: {x:+} {} · {} {} · {} {w}",
                    l.tr("from center", "от центра"),
                    l.tr("sheet", "лист"),
                    d.width(),
                    l.tr("text", "текст")
                )
            }
            ListMarker | ListText => format!("{} {}", l.tr("Level", "Уровень"), self.level()),
            TableColumn(n) => format!(
                "{} {n}: {} {}",
                l.tr("Column", "Столбец"),
                l.tr("width", "ширина"),
                self.column_width(n)
            ),
            _ => {
                let i = margin_index(h);
                let name = [
                    l.tr("Left margin", "Поле слева"),
                    l.tr("Right margin", "Поле справа"),
                    l.tr("Top margin", "Поле сверху"),
                    l.tr("Bottom margin", "Поле снизу"),
                ][i];
                format!("{name}: {} · {} {w}", d.margins[i], l.tr("text", "текст"))
            }
        })
    }
    pub fn begin_drag(&mut self, h: Handle, x: u16) -> RulerAction {
        if self.locked && h.layout() {
            return RulerAction::LockedNotice;
        }
        if matches!(h, TopMargin | BottomMargin) || !self.handles().contains(&h) {
            return RulerAction::None;
        }
        self.focus = Some(h);
        self.drag = Some((x, self.draft));
        self.shift = 0;
        RulerAction::None
    }
    /// Feed the hit list returned by paint. A drag retains capture off the ruler row.
    pub fn mouse(
        &mut self,
        event: ratatui_crossterm::crossterm::event::MouseEvent,
        hits: &[(u16, u16, Handle)],
    ) -> RulerAction {
        use ratatui_crossterm::crossterm::event::{MouseButton::Left, MouseEventKind as M};
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        match event.kind {
            M::Down(Left) => {
                if let Some(&(_, _, handle)) = hits
                    .iter()
                    .find(|&&(x, y, _)| x == event.column && y == event.row)
                {
                    self.begin_drag(handle, event.column)
                } else {
                    RulerAction::None
                }
            }
            M::Drag(Left) => self.drag_to(event.column, ctrl),
            M::Up(Left) if self.drag.is_some() => self.commit(),
            _ => RulerAction::None,
        }
    }
    pub fn drag_to(&mut self, x: u16, ctrl: bool) -> RulerAction {
        let Some((start, d)) = self.drag else {
            return RulerAction::None;
        };
        self.draft = d;
        self.shift = 0;
        self.adjust(i32::from(x) - i32::from(start), ctrl)
    }
    fn adjust(&mut self, delta: i32, single: bool) -> RulerAction {
        let Some(h) = self.focus else {
            return RulerAction::None;
        };
        if self.locked && h.layout() {
            return RulerAction::LockedNotice;
        }
        let d = &mut self.draft;
        let w = i32::from(d.text_width);
        match h {
            LeftEdge | RightEdge => {
                let step = if h == LeftEdge { -delta } else { delta };
                let change = if single {
                    step.clamp(40 - w, 160 - w)
                } else {
                    2 * step.clamp((40 - w) / 2, (160 - w) / 2)
                };
                let before = d.width();
                d.resize(change, single.then_some(h));
                d.text_width = (w + d.width() - before) as u16;
            }
            ListMarker | ListText | TableColumn(_) => {
                self.shift = self.shift.saturating_add(delta).clamp(-65535, 65535)
            }
            _ => {
                let i = margin_index(h);
                let prev = i32::from(d.margins[i]);
                let step = if h == RightMargin { -delta } else { delta };
                let mut change = step.clamp(-prev, if i < 2 { 16 - prev } else { 4 - prev });
                if i < 2 {
                    change = change.clamp(w - 160, w - 40);
                    d.text_width = (w - change) as u16;
                }
                d.margins[i] = (prev + change) as u16;
            }
        }
        RulerAction::None
    }
    pub fn cancel(&mut self) -> RulerAction {
        self.draft = self.original;
        self.focus = None;
        self.drag = None;
        self.shift = 0;
        RulerAction::Cancelled
    }
    pub fn commit(&mut self) -> RulerAction {
        let action = match self.focus {
            Some(ListMarker | ListText) => RulerAction::AdjustListIndent {
                level: self.level(),
            },
            Some(TableColumn(n)) => RulerAction::AlignTableColumn {
                column: n,
                width: self.column_width(n),
            },
            Some(_) if self.locked => RulerAction::LockedNotice,
            Some(_) => {
                self.original = self.draft;
                RulerAction::CommitDocLayout(self.original)
            }
            None => RulerAction::None,
        };
        self.cancel();
        action
    }
    pub fn key(&mut self, key: KeyEvent, settings: &TreeSettings) -> RulerAction {
        if key.kind == ratatui_crossterm::crossterm::event::KeyEventKind::Release {
            return RulerAction::None;
        }
        if key.code == KeyCode::Char('l') && key.modifiers == KeyModifiers::CONTROL {
            return self.toggle_lock(settings);
        }
        match key.code {
            KeyCode::F(6) if self.focus.is_none() => self.focus = Some(LeftEdge),
            _ if self.focus.is_none() => {}
            KeyCode::Tab | KeyCode::BackTab => {
                let v = self.handles();
                let i = v.iter().position(|h| Some(*h) == self.focus).unwrap_or(0);
                let step = if key.code == KeyCode::BackTab {
                    v.len() - 1
                } else {
                    1
                };
                self.focus = Some(v[(i + step) % v.len()]);
                self.shift = 0;
                self.drag = None;
            }
            KeyCode::Left | KeyCode::Right => {
                return self.adjust(
                    if key.code == KeyCode::Left { -1 } else { 1 },
                    key.modifiers.contains(KeyModifiers::SHIFT),
                );
            }
            KeyCode::Enter => return self.commit(),
            KeyCode::Esc => return self.cancel(),
            _ => {}
        }
        RulerAction::None
    }
}
fn margin_index(h: Handle) -> usize {
    match h {
        LeftMargin => 0,
        RightMargin => 1,
        TopMargin => 2,
        BottomMargin => 3,
        _ => unreachable!(),
    }
}

pub(crate) fn paint_split(
    buf: &mut Buffer,
    left: SheetPlan,
    right: SheetPlan,
    mode: RulerMode,
    state: &RulerState,
    g: ChromeGlyphs,
    theme: &Theme,
) -> Vec<(u16, u16, Handle)> {
    let mut hits = paint_band(buf, left, mode, state, g, theme, false);
    if left.area.right() < right.area.x
        && let Some(&(_, y, _)) = hits.first()
    {
        for x in left.area.right().max(buf.area.x)..right.area.x.min(buf.area.right()) {
            buf[(x, y)].reset();
            buf[(x, y)].set_style(theme.canvas());
        }
    }
    hits.extend(paint(buf, right, mode, state, g, theme));
    hits
}

/// The full band immediately precedes the page; thin uses its last top-padding row.
pub(crate) fn paint(
    buf: &mut Buffer,
    plan: SheetPlan,
    mode: RulerMode,
    state: &RulerState,
    g: ChromeGlyphs,
    theme: &Theme,
) -> Vec<(u16, u16, Handle)> {
    paint_band(buf, plan, mode, state, g, theme, true)
}
fn paint_band(
    buf: &mut Buffer,
    plan: SheetPlan,
    mode: RulerMode,
    state: &RulerState,
    mut g: ChromeGlyphs,
    theme: &Theme,
    show_lock: bool,
) -> Vec<(u16, u16, Handle)> {
    let mut hits = vec![];
    let full = mode == RulerMode::Full && buf.area.height >= 26;
    if mode == RulerMode::Off || plan.paper().width == 0 || (!full && plan.text.y <= plan.page.y) {
        return hits;
    }
    let y = if full { plan.page.y } else { plan.text.y }.saturating_sub(1);
    if y < buf.area.y || y >= buf.area.bottom() {
        return hits;
    }
    let p = plan.paper();
    let t = plan.text;
    let simple = !g.mono && g.tick == "|" && g.edge_left == "├";
    let mut fill = " ";
    if g.mono {
        (g.tick, g.margin_left, g.margin_right) = (":", ">", "<");
        (g.handle_left, g.handle_right) = ("[", "]");
        (g.manual_wrap, g.indent_level, fill) = ("!", "'", "-");
    } else if simple {
        (g.tick, g.margin_left, g.margin_right) = ("┬", "│", "│");
        (g.manual_wrap, g.indent_level, fill) = (":", ":", "─");
        (g.handle_left, g.handle_right) = (g.edge_left, g.edge_right);
    }
    let track = theme.page().patch(theme.page_mark());
    for x in plan.area.x.max(buf.area.x)..plan.area.right().min(buf.area.right()) {
        let cell = &mut buf[(x, y)];
        cell.reset();
        cell.set_style(theme.canvas());
    }
    let mut put = |x: u16, s: &str, style, h: Option<Handle>| {
        if x < buf.area.x || x >= buf.area.right() {
            return;
        }
        let ink = if h.is_some() && state.focus == h {
            theme.ribbon_focused_style()
        } else {
            style
        };
        buf.set_string(x, y, s, ink);
        if let Some(h) = h {
            hits.push((x, y, h));
        }
    };
    let active = full || state.focus.is_some();
    for x in p.x..p.right() {
        let in_text = t.x <= x && x < t.right();
        put(x, if active && !in_text { fill } else { " " }, track, None);
    }
    if active {
        let minor = if g.mono { "." } else { g.space };
        let mut markers = Vec::new();
        let mut n = 0;
        for m in &state.markers {
            let (s, h) = match m.kind {
                Kind::ListBullet => (g.bullet, Some(ListMarker)),
                Kind::ListText => (g.item_text, Some(ListText)),
                Kind::TableColumn => {
                    n += 1;
                    (g.table_column, Some(TableColumn(n)))
                }
                Kind::ManualWrap => (g.manual_wrap, None),
                Kind::Indent => (g.indent_level, None),
            };
            let shift = match (state.focus, h) {
                (Some(ListMarker | ListText), Some(ListMarker | ListText)) => state.shift * 2,
                (Some(TableColumn(k)), Some(TableColumn(j))) if j >= k => state.shift,
                _ => 0,
            };
            let col = i32::from(m.column) + shift;
            if (0..i32::from(t.width)).contains(&col) {
                markers.push((col as u16, s, h));
            }
        }
        let mut i = 0;
        while i < t.width {
            if i % 10 == 0 {
                let n = i.to_string();
                if n.len() <= usize::from(t.width - i)
                    && !markers
                        .iter()
                        .any(|(col, _, _)| (i..i + n.len() as u16).contains(col))
                {
                    put(t.x + i, &n, theme.chrome_muted_on(theme.page()), None);
                }
                i += n.len() as u16;
            } else {
                put(
                    t.x + i,
                    if i % 5 == 0 { g.tick } else { minor },
                    track,
                    None,
                );
                i += 1;
            }
        }
        for (col, s, h) in markers {
            put(t.x + col, s, track, h);
        }
    }
    let edges = if state.locked {
        [g.edge_left, g.edge_right]
    } else {
        [g.handle_left, g.handle_right]
    };
    for (x, h, s) in [
        (p.x, LeftEdge, edges[0]),
        (p.right() - 1, RightEdge, edges[1]),
    ] {
        if full || state.focus == Some(h) {
            put(x, s, track, Some(h));
        }
    }
    if plan.pad_left > 0 && (active || plan.pad_right > 0) {
        put(t.x - 1, g.margin_left, track, Some(LeftMargin));
    }
    let lock = if state.locked { g.locked } else { g.unlocked };
    let len = lock.chars().count() as u16;
    let outside = plan.area.right().saturating_sub(p.right()) >= len;
    let mut margin = t.right();
    if show_lock && outside {
        put(p.right(), lock, theme.editor_text_on(theme.canvas()), None);
    } else if show_lock && p.width > 1 {
        let room = p.right().saturating_sub(t.right()).saturating_sub(1);
        let compact = if state.locked { "=" } else { "_" };
        let (label, width) = if len > 1 && room < len {
            (compact, 1)
        } else {
            (lock, len)
        };
        let start = p.right() - u16::from(full && room > width) - width;
        if g.mono && start >= p.x + 2 {
            margin = margin.min(start - 2);
            put(start - 1, " ", track, None);
        }
        put(start, label, theme.editor_text_on(theme.page()), None);
    }
    if plan.pad_right > 0 && (active || plan.pad_left > 0) {
        put(margin, g.margin_right, track, Some(RightMargin));
    }
    if !full {
        hits.extend([(p.x, y, LeftEdge), (p.right() - 1, y, RightEdge)]);
    }
    hits
}
#[cfg(test)]
#[path = "ruler_tests.rs"]
mod tests;

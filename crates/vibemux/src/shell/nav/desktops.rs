//! Local navigation only. Desktop indices are zero-based within a session.
use super::windows::{Details, Grid, Info, NavIntent, WindowCard};
use crate::{
    compositor::{CompositorLayer, LayerSurface, SurfaceSnapshot},
    input::{KeyCode as K, KeyEvent, KeyEventKind},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Widget,
};
use vibe_mux::protocol::SessionId;
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::{mix_color, palette::*},
};

#[derive(Clone, Copy)]
pub struct View {
    pub width: u16,
    pub height: u16,
    pub tier: UiTier,
    pub lang: UiLang,
}
impl View {
    pub(super) fn tokens(self) -> UiTokens {
        UiTokens::for_tier(self.tier)
    }
    pub(super) fn label(self, b: &mut Buffer, r: Rect, text: &str, style: Style) {
        Line::styled(text, style).render(r.intersection(b.area), b);
    }
    pub(super) fn paint(self, fg: Color, bg: Color) -> Style {
        if self.tier == UiTier::T3 {
            Style::default().fg(fg).bg(bg)
        } else {
            Style::default()
        }
    }
    pub(super) fn put(
        self,
        b: &mut Buffer,
        x: u16,
        y: u16,
        w: u16,
        text: &str,
        style: Style,
    ) -> u16 {
        let width = w.min(Line::raw(text).width() as u16);
        self.label(b, Rect::new(x, y, width, 1), text, style);
        x.saturating_add(width)
    }
    pub(super) fn panel(self, b: &mut Buffer, r: Rect, fg: Color, bg: Color, heavy: bool) {
        if r.width < 2
            || r.height < 2
            || r.x < b.area.x
            || r.y < b.area.y
            || r.right() > b.area.right()
            || r.bottom() > b.area.bottom()
        {
            return;
        }
        let [tl, tr, bl, br, h, v] = if heavy {
            ["┏", "┓", "┗", "┛", "━", "┃"]
        } else {
            ["╭", "╮", "╰", "╯", "─", "│"]
        };
        let edge = self.paint(fg, bg);
        let fill = self.paint(TXT, bg);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let ch = match (x == r.x, x + 1 == r.right(), y == r.y, y + 1 == r.bottom()) {
                    (true, _, true, _) => tl,
                    (_, true, true, _) => tr,
                    (true, _, _, true) => bl,
                    (_, true, _, true) => br,
                    (true, _, _, _) | (_, true, _, _) => v,
                    (_, _, true, _) | (_, _, _, true) => h,
                    _ => " ",
                };
                let cell = &mut b[(x, y)];
                cell.reset();
                cell.set_symbol(ch)
                    .set_style(if ch == " " { fill } else { edge });
            }
        }
    }
    pub(super) fn overview(self, id: u64, title: &str, filter: &str, focus: bool) -> LayerSurface {
        let rect = Rect::new(0, 0, self.width, self.height);
        let mut cells = Buffer::empty(rect);
        let b = &mut cells;
        b.set_style(rect, self.tokens().launcher);
        self.put(
            b,
            2,
            1,
            14,
            title,
            self.tokens().launcher.add_modifier(Modifier::BOLD),
        );
        let x = self.search_x();
        if x > 16 && self.height >= 3 {
            self.panel(
                b,
                Rect::new(x, 0, self.width - x - 2, 3),
                if focus { ACC } else { FAINT },
                CARD,
                false,
            );
            let end = self.put(
                b,
                x + 2,
                1,
                self.width - x - 7,
                &format!("⌕ {filter}"),
                self.paint(if focus { TXT } else { DIM }, CARD),
            );
            if focus {
                self.put(b, end, 1, 1, "▏", self.paint(ACC, CARD));
            }
        }
        LayerSurface {
            id,
            layer: CompositorLayer::Overlay,
            rect,
            exclusive_zone: Default::default(),
            cells,
            opacity_dim: false,
        }
    }
    pub(super) fn search_x(self) -> u16 {
        self.width.saturating_sub((self.width / 3).min(36))
    }
    pub(super) fn footer(self, b: &mut Buffer, items: &[(&str, &str)]) {
        let y = self.height.saturating_sub(1);
        b.set_style(Rect::new(0, y, self.width, 1), self.paint(TXT, BAR));
        let mut x = 2;
        for &(k, l) in items {
            let w = Line::raw(k).width() + Line::raw(l).width() + 5;
            if x as usize + w > self.width as usize {
                break;
            }
            x = self.put(
                b,
                x,
                y,
                20,
                &format!(" {k} "),
                self.tokens().key_tip.add_modifier(Modifier::BOLD),
            ) + 1;
            x = self.put(b, x, y, 30, l, self.tokens().slim_bar) + 2;
        }
    }
}
pub struct Desktop<'a> {
    pub title: &'a str,
    pub snapshot: &'a SurfaceSnapshot,
    pub windows: &'a [WindowCard<'a>],
}
pub struct Session<'a> {
    pub id: SessionId,
    pub name: &'a str,
    pub desktops: &'a [Desktop<'a>],
}
#[derive(Default)]
pub struct AllDesktops {
    session: usize,
    desktop: usize,
    window: Option<usize>,
    sessions_focused: bool,
}
fn top(v: View) -> u16 {
    7 + (v.height.saturating_sub(6) / 3).min(10)
}
impl AllDesktops {
    pub fn new(session: usize, desktop: usize) -> Self {
        Self {
            session,
            desktop,
            ..Default::default()
        }
    }
    pub fn key(&mut self, v: View, sessions: &[Session<'_>], event: KeyEvent) -> Option<NavIntent> {
        if event.kind == KeyEventKind::Release {
            return None;
        }
        let k = event.code;
        if k == K::Esc {
            return Some(NavIntent::Dismiss);
        }
        let s = sessions.get(self.session)?;
        let multiple = sessions.len() > 1;
        if self.sessions_focused && multiple {
            match k {
                K::Left | K::Right => {
                    self.session = if k == K::Left {
                        self.session.saturating_sub(1)
                    } else {
                        (self.session + 1).min(sessions.len() - 1)
                    };
                    self.desktop = 0;
                }
                K::Down => self.sessions_focused = false,
                K::Enter => return Some(NavIntent::Session(s.id)),
                _ => {}
            }
            return None;
        }
        self.desktop = self.desktop.min(s.desktops.len());
        let items = s.desktops.get(self.desktop).map_or(&[][..], |d| d.windows);
        match k {
            K::Char('/') => return Some(NavIntent::Search),
            K::Char('m' | 'M') => {
                return items
                    .get(self.window.unwrap_or(0))
                    .map(|w| NavIntent::Move(w.id));
            }
            K::Char('l' | 'L') => {
                return items
                    .get(self.window.unwrap_or(0))
                    .map(|w| NavIntent::Link(w.id));
            }
            _ => {}
        }
        if let Some(i) = self.window {
            let grid = Grid::new(v, top(v), items.len());
            if k == K::Enter {
                return items.get(i).map(WindowCard::activate);
            }
            if k == K::Up && i < grid.cols {
                self.window = None;
            } else if let Some(next) = grid.step(k, i, items.len()) {
                self.window = Some(next);
            }
            return None;
        }
        match k {
            K::Up => self.sessions_focused = multiple,
            K::Down if !items.is_empty() => self.window = Some(0),
            K::Left => self.desktop = self.desktop.saturating_sub(1),
            K::Right => self.desktop = (self.desktop + 1).min(s.desktops.len()),
            K::Enter if self.desktop < s.desktops.len() => {
                return Some(NavIntent::Desktop(s.id, self.desktop));
            }
            K::Enter | K::Char('+') => return Some(NavIntent::NewDesktop(s.id)),
            _ => {}
        }
        None
    }
    pub fn render(&self, v: View, sessions: &[Session<'_>]) -> LayerSurface {
        self.render_with(v, sessions, &|_| Info::default())
    }
    pub fn render_with(
        &self,
        v: View,
        sessions: &[Session<'_>],
        details: &Details<'_>,
    ) -> LayerSurface {
        let tr = |en, ru| v.lang.tr(en, ru);
        let mut layer = v.overview(
            3,
            tr("All desktops", "Все столы"),
            tr("Find window or desktop", "Найти окно или стол"),
            false,
        );
        let b = &mut layer.cells;
        let Some(s) = sessions.get(self.session) else {
            return layer;
        };
        if v.width < 30 || v.height < 14 {
            return layer;
        }
        if sessions.len() > 1 {
            let mut x = 16;
            let limit = v.search_x() - 1;
            let count = ((limit - x) / 12).max(1) as usize;
            let start = self.session.saturating_sub(count - 1);
            for (i, item) in sessions.iter().enumerate().skip(start) {
                if x + 3 > limit {
                    break;
                }
                let style = if i == self.session {
                    v.paint(BG, TEAL).add_modifier(if self.sessions_focused {
                        Modifier::REVERSED
                    } else {
                        Modifier::BOLD
                    })
                } else {
                    v.paint(DIM, CARD)
                };
                x = v.put(
                    b,
                    x,
                    1,
                    (limit - x).min(12),
                    &format!(" {} ", item.name),
                    style,
                ) + 1;
            }
            v.put(
                b,
                x + 1,
                1,
                limit.saturating_sub(x + 1),
                tr("sessions", "сессии"),
                v.paint(FAINT, PANEL),
            );
        }
        let n = s.desktops.len();
        let selected = self.desktop.min(n);
        let count = n.min(((v.width - 10) / 16).max(1) as usize);
        let start = selected
            .saturating_sub(count.saturating_sub(1))
            .min(n - count);
        let stride = (v.width - 4) / count.max(1) as u16;
        let top = top(v);
        let h = top - 7;
        for (i, d) in s.desktops.iter().enumerate().skip(start).take(count) {
            let x = 2 + (i - start) as u16 * stride;
            let w = (stride - 2).min(v.width - 9 - x);
            let on = i == selected;
            let bg = if on { SEL } else { CARD };
            v.panel(
                b,
                Rect::new(x, 4, w, h),
                if on { ACC } else { FAINT },
                bg,
                on,
            );
            let style = if on {
                v.paint(TXT, bg).add_modifier(Modifier::BOLD)
            } else {
                v.paint(DIM, bg)
            };
            v.put(
                b,
                x + 2,
                4,
                w - 5,
                &format!(" {} {} ", i + 1, d.title),
                style,
            );
            if let Some((badge, col)) = d
                .windows
                .iter()
                .filter_map(|c| details(c.id).desktop_mark)
                .max_by_key(|(_, col)| *col == RED)
            {
                v.put(
                    b,
                    x + w - 3,
                    4,
                    1,
                    badge,
                    v.paint(col, bg).add_modifier(Modifier::BOLD),
                );
            }
            let mini = crate::compositor::thumbnail_surface(d.snapshot, w - 4, h - 2);
            for y in 0..h - 2 {
                for j in 0..w - 4 {
                    let c = &mini[(j, y)];
                    let (ch, fg) = match c.symbol() {
                        " " if c.fg == Color::Reset => (" ", TXT),
                        "│" | "┃" => ("│", FAINT),
                        "─" | "━" => ("─", FAINT),
                        s => (
                            if s.trim().is_empty() { " " } else { "▬" },
                            mix_color(bg, if c.fg == Color::Reset { BLUE } else { c.fg }, 0.55),
                        ),
                    };
                    b[(x + 2 + j, 5 + y)]
                        .set_symbol(ch)
                        .set_style(v.paint(fg, bg));
                }
            }
        }
        let add = v.width - 8;
        v.panel(
            b,
            Rect::new(add, 4, 6, h),
            if selected == n { ACC } else { FAINT },
            PANEL,
            selected == n,
        );
        v.put(
            b,
            add + 2,
            4 + (h - 1) / 2,
            1,
            "+",
            v.paint(ACC, PANEL).add_modifier(Modifier::BOLD),
        );
        if let Some(d) = s.desktops.get(selected) {
            let x = v.put(
                b,
                2,
                top - 2,
                v.width / 2,
                &format!("{} {} · {}", tr("Desktop", "Стол"), selected + 1, d.title),
                v.paint(TXT, PANEL).add_modifier(Modifier::BOLD),
            );
            let n = d.windows.len();
            let noun = if n % 10 == 1 && n % 100 != 11 {
                "окно"
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                "окна"
            } else {
                "окон"
            };
            let mut desc = format!(
                "— {n} {}",
                tr(if n == 1 { "window" } else { "windows" }, noun)
            );
            if let Some(layout) = d.windows.first().and_then(|w| details(w.id).layout) {
                desc += &format!(" · {} «{layout}»", tr("grid", "сетка"));
            }
            v.put(
                b,
                x + 1,
                top - 2,
                v.width - x - 2,
                &desc,
                v.paint(DIM, PANEL),
            );
            Grid::new(v, top, n).draw(
                v,
                b,
                d.windows,
                Some(self.window.unwrap_or(0)),
                false,
                details,
            );
        }
        let keys = [
            ("←→", tr("desktop", "стол")),
            ("↓", tr("windows", "к окнам")),
            ("Enter", tr("open", "открыть")),
            ("M", tr("move", "переместить")),
            ("L", tr("link", "связать")),
            ("/", tr("find", "найти")),
            ("Esc", tr("back", "назад")),
        ];
        if v.width < 100 {
            v.footer(b, &[keys[0], keys[1], keys[2], keys[5], keys[6]])
        } else {
            v.footer(b, &keys)
        }
        layer
    }
}

/// Rebase the work area to (0,0) before scaling either preview.
pub fn work_snapshot(frame: &Buffer) -> Buffer {
    let mut area = frame.area;
    area.height = area.height.saturating_sub(1);
    let mut result = Buffer::empty(area);
    if area.height > 0 {
        result
            .content
            .clone_from_slice(&frame.content[area.width as usize..]);
    }
    result
}

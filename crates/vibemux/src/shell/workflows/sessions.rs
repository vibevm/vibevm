#![deny(unsafe_code)]
//! Client-owned session snapshots. Only running sessions are selectable.
use crate::compositor::{CompositorLayer, LayerSurface};
use crate::{input::KeyCode, services::sessions::WelcomeBack};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
};
use vibe_mux::protocol::{SessionId, Size};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::{mix_color, palette::*},
};
/// Coordinates are relative to the workflow, never the outer terminal.
pub(super) struct Canvas<'a>(pub Rect, pub &'a mut Buffer, pub UiTier);
impl Canvas<'_> {
    pub fn text(&mut self, x: u16, y: u16, s: &str, fg: Color, bg: Color, bold: bool) -> u16 {
        let mut st = if self.2 == UiTier::T3 {
            Style::default().fg(fg).bg(bg)
        } else if bg == ACC {
            UiTokens::for_tier(self.2).key_tip
        } else if bg == SEL {
            UiTokens::for_tier(self.2).selection
        } else {
            Style::default()
        };
        if bold {
            st = st.add_modifier(Modifier::BOLD)
        }
        let mut x = x;
        if y >= self.0.height {
            return x;
        }
        for ch in s.chars().take(self.0.width.saturating_sub(x) as usize) {
            let cell = &mut self.1[(self.0.x + x, self.0.y + y)];
            cell.reset();
            cell.set_char(if ch.is_control() { ' ' } else { ch })
                .set_style(st);
            x += 1;
        }
        x
    }
    pub fn fill(&mut self, r: Rect, bg: Color) {
        let blank = " ".repeat(r.width as usize);
        for y in r.y..r.bottom() {
            self.text(r.x, y, &blank, TXT, bg, false);
        }
    }
    pub fn panel(&mut self, r: Rect, fg: Color, bg: Color, heavy: bool) {
        if r.width < 2 || r.height < 2 {
            return;
        }
        let [a, b, c, d, h, v] = if heavy {
            ["┏", "┓", "┗", "┛", "━", "┃"]
        } else {
            ["╭", "╮", "╰", "╯", "─", "│"]
        };
        let line = h.repeat(r.width as usize - 2);
        self.fill(r, bg);
        self.text(r.x, r.y, &format!("{a}{line}{b}"), fg, bg, false);
        self.text(r.x, r.bottom() - 1, &format!("{c}{line}{d}"), fg, bg, false);
        for y in r.y + 1..r.bottom() - 1 {
            for x in [r.x, r.right() - 1] {
                self.text(x, y, v, fg, bg, false);
            }
        }
    }
    pub fn badge(&mut self, x: u16, y: u16, key: &str) -> u16 {
        self.text(x, y, &format!(" {key} "), BG, ACC, true)
    }
    pub fn footer(&mut self, bg: Color, items: &[(&str, &str)]) {
        let y = self.0.height.saturating_sub(1);
        self.fill(Rect::new(0, y, self.0.width, 1), bg);
        let mut x = 2;
        for (key, title) in items {
            x = self.badge(x, y, key);
            x = self.text(x + 1, y, title, DIM, bg, false) + 2;
        }
    }
}
pub struct Desktop<'a> {
    pub name: &'a str,
    pub size: Size,
    pub windows: &'a [Rect],
}
pub struct Running<'a> {
    pub id: SessionId,
    pub name: &'a str,
    pub path: &'a str,
    pub desktops: &'a [Desktop<'a>],
    pub clients: &'a [&'a str],
    pub detached_since: &'a str,
    pub activity: &'a str,
}
#[derive(Debug, PartialEq, Eq)]
pub enum SessionIntent {
    New,
    Attach { id: SessionId, view_only: bool },
}
#[derive(Default)]
pub struct SessionPicker {
    pub(crate) selected: usize,
    pub host_status: String,
    pub folder: String,
    non_git: bool,
    pub name: String,
    pub grid: String,
}
impl SessionPicker {
    pub fn prefill(&mut self, folder: &str, repo: Option<&str>, l: UiLang) {
        self.folder = folder.into();
        self.non_git = repo.is_none();
        self.name = repo
            .or_else(|| std::path::Path::new(folder).file_name()?.to_str())
            .unwrap_or_default()
            .into();
        self.grid = l.tr("Tiled ▾", "Плитка ▾").into();
    }
    pub fn key(&mut self, key: KeyCode, rows: &[Running<'_>]) -> Option<SessionIntent> {
        use KeyCode::*;
        self.selected = self.selected.min(rows.len());
        match key {
            Down | Right => self.selected = (self.selected + 1).min(rows.len()),
            Up | Left => self.selected = self.selected.saturating_sub(1),
            Char('n' | 'N') => return Some(SessionIntent::New),
            Enter if self.selected == rows.len() => return Some(SessionIntent::New),
            Enter | Char('v' | 'V') => {
                return Some(SessionIntent::Attach {
                    id: rows.get(self.selected)?.id,
                    view_only: key != Enter,
                });
            }
            _ => (),
        }
        None
    }
    pub fn render(
        &self,
        rows: &[Running<'_>],
        l: UiLang,
        tier: UiTier,
        area: Rect,
        b: &mut Buffer,
    ) {
        let a = area.intersection(b.area);
        let mut c = Canvas(a, b, tier);
        let (w, h) = (a.width, a.height);
        c.fill(Rect::new(0, 0, w, h), PANEL);
        if w < 16 || h < 6 {
            return;
        }
        let x = c.text(2, 1, l.tr("Sessions", "Сессии"), TXT, PANEL, true);
        c.text(x + 2, 1, &self.host_status, DIM, PANEL, false);
        if w >= 80 {
            c.panel(Rect::new(w - 36, 0, 34, 3), FAINT, CARD, false);
            c.text(
                w - 34,
                1,
                l.tr("⌕ Find session", "⌕ Найти сессию"),
                DIM,
                CARD,
                false,
            );
        }
        c.text(2, 3, l.tr("RUNNING", "РАБОТАЮТ"), FAINT, PANEL, true);
        let selected = self.selected.min(rows.len());
        let cols = if w >= 104 { 2 } else { 1 };
        let width = (w - 2) / cols - 2;
        let count = usize::from(cols);
        let first = (selected.min(rows.len().saturating_sub(1)) / count) * count;
        if h >= 19 {
            for (i, row) in rows.iter().enumerate().skip(first).take(count) {
                row.card(
                    &mut c,
                    l,
                    Rect::new(2 + (i - first) as u16 * (width + 2), 4, width, 14),
                    i == selected,
                );
            }
        } else if let Some(row) = rows.get(selected) {
            c.text(2, 4, row.name, TXT, SEL, true);
        }
        let new = selected == rows.len();
        if h >= 31 || new {
            let y = if h >= 31 { 19 } else { 4 };
            let x = 2;
            c.panel(
                Rect::new(x, y, width, 10),
                if new { ACC } else { FAINT },
                PANEL,
                new,
            );
            let title = l.tr("+ New session", "+ Новая сессия");
            c.text(x + 2, y + 1, title, ACC, PANEL, true);
            for (dy, label, value) in [
                (3, l.tr("Folder", "Папка"), &self.folder),
                (5, l.tr("Name", "Имя"), &self.name),
                (7, l.tr("Grid", "Сетка"), &self.grid),
            ] {
                c.text(x + 2, y + dy, label, DIM, PANEL, false);
                let end = c.text(x + 11, y + dy, value, TXT, CARD2, false);
                if dy == 5 && !self.non_git && !value.is_empty() && end + 10 < w {
                    c.text(
                        end + 2,
                        y + dy,
                        l.tr("from Git", "из Git"),
                        FAINT,
                        PANEL,
                        false,
                    );
                }
            }
        }
        if h >= 33 {
            c.text(
                2,
                h - 3,
                l.tr(
                    "Ctrl+B s — here from any session · ↑ from All desktops",
                    "Ctrl+B s — сюда из любой сессии · ↑ на «Все столы» — тоже сюда",
                ),
                FAINT,
                PANEL,
                false,
            );
        }
        c.footer(
            BAR,
            &[
                ("Enter", l.tr("attach", "подключиться")),
                ("V", l.tr("view only", "только смотреть")),
                ("O", l.tr("detach others", "отключить остальных")),
                ("N", l.tr("new", "новая")),
                (",", l.tr("name", "имя")),
                ("X", l.tr("close…", "закрыть…")),
                ("Esc", l.tr("back", "назад")),
            ],
        );
    }
}
fn counts(l: UiLang, desks: usize, windows: usize, sep: &str) -> String {
    fn noun(n: usize, forms: [&'static str; 3]) -> &'static str {
        match (n % 100, n % 10) {
            (11..=14, _) => forms[2],
            (_, 1) => forms[0],
            (_, 2..=4) => forms[1],
            _ => forms[2],
        }
    }
    let d = l.tr(
        if desks == 1 { "desktop" } else { "desktops" },
        noun(desks, ["стол", "стола", "столов"]),
    );
    let w = l.tr(
        if windows == 1 { "window" } else { "windows" },
        noun(windows, ["окно", "окна", "окон"]),
    );
    format!("{desks} {d}{sep}{windows} {w}")
}
pub const SELF_CLIENT: &str = "\0";
impl Running<'_> {
    fn card(&self, c: &mut Canvas, l: UiLang, r: Rect, sel: bool) {
        let bg = if sel { SEL } else { CARD };
        c.panel(r, if sel { ACC } else { FAINT }, bg, sel);
        let x = r.x + 2;
        let end = c.text(x, 5, self.name, TXT, bg, true);
        c.text(end + 1, 5, self.path, DIM, bg, false);
        let meta = counts(
            l,
            self.desktops.len(),
            self.desktops.iter().map(|d| d.windows.len()).sum(),
            " · ",
        );
        if r.width >= 38 {
            c.text(
                r.right() - 2 - meta.chars().count() as u16,
                5,
                &meta,
                DIM,
                bg,
                false,
            );
        }
        let n = self
            .desktops
            .len()
            .min(((r.width - 2) / 10) as usize)
            .max(1);
        let step = (r.width - 2) / n as u16;
        for (i, d) in self.desktops.iter().take(n).enumerate() {
            d.miniature(c, Rect::new(x + i as u16 * step, 7, step - 2, 7), i + 1);
        }
        let (icon, col, status) = self.status(l);
        c.text(x, 15, icon, col, bg, true);
        c.text(x + 2, 15, &status, TXT, bg, false);
        c.text(x, 16, self.activity, DIM, bg, false);
    }
    pub(crate) fn status(&self, l: UiLang) -> (&'static str, Color, String) {
        if self.clients.contains(&SELF_CLIENT) {
            let n = self.clients.len();
            let status = if n == 1 {
                l.tr("you are attached", "подключены вы").to_owned()
            } else {
                let noun = match (n % 100, n % 10) {
                    (11..=14, _) => "терминалов",
                    (_, 1) => "терминал",
                    (_, 2..=4) => "терминала",
                    _ => "терминалов",
                };
                if l == UiLang::En {
                    format!("{n} terminals attached")
                } else {
                    format!("подключено {n} {noun}")
                }
            };
            ("●", GREEN, status)
        } else if self.clients.is_empty() {
            (
                "●",
                GREEN,
                format!(
                    "{}{}",
                    l.tr("nobody attached", "никто не подключён"),
                    self.detached_since
                ),
            )
        } else {
            (
                "◐",
                BLUE,
                format!(
                    "{} · {}",
                    l.tr("another terminal attached", "подключён другой терминал"),
                    self.clients.join(", ")
                ),
            )
        }
    }
}
impl Desktop<'_> {
    fn miniature(&self, c: &mut Canvas, r: Rect, index: usize) {
        c.panel(r, FAINT, CARD, false);
        let title = format!(" {index}  {} ", self.name);
        c.text(
            r.x + 1,
            r.y,
            &title
                .chars()
                .take((r.width - 2) as usize)
                .collect::<String>(),
            DIM,
            CARD,
            false,
        );
        let scale = |v: u16, n: u16, len: u16| {
            (u32::from(v.min(n)) * u32::from(len) / u32::from(n.max(1))) as u16
        };
        let x = |v| r.x + 2 + scale(v, self.size.cols, r.width - 4);
        let y = |v| r.y + 1 + scale(v, self.size.rows, r.height - 2);
        let columns =
            self.windows.len() > 1 && self.windows.iter().all(|w| w.height == self.size.rows);
        let colors = if self.windows.len() == 1 {
            [AMBER; 3]
        } else if columns {
            [GREEN, TEAL, RED]
        } else {
            [BLUE, GREEN, AMBER]
        };
        for (i, w) in self.windows.iter().enumerate() {
            let right = x(w.right());
            let bottom = y(w.bottom());
            let ink = mix_color(CARD, colors[i % 3], 0.55);
            for py in y(w.y)..bottom {
                for px in x(w.x)..right {
                    if columns && px + 1 == right && w.right() == self.size.cols {
                        continue;
                    }
                    let gutter = u16::from(columns || w.right() < self.size.cols);
                    let stroke = (u32::from(px) * 7 + u32::from(py) * 3) % 9 < 4
                        && right - px > gutter + 2 * (py % 3);
                    let (ch, col) = if px + 1 == right && w.right() < self.size.cols {
                        ("│", FAINT)
                    } else if py + 1 == bottom && w.bottom() < self.size.rows {
                        ("─", FAINT)
                    } else if stroke {
                        ("▬", ink)
                    } else {
                        (" ", ink)
                    };
                    c.text(px, py, ch, col, CARD, false);
                }
            }
        }
    }
}
pub enum Event<'a> {
    Output(&'a str),
    Exit(usize),
    Bell(&'a str),
    Finished(&'a str),
}
pub struct ReturnCard<'a> {
    pub history: &'a WelcomeBack,
    pub size: Size,
    pub session: &'a str,
    pub away: &'a str,
    pub events: &'a [(&'a str, Event<'a>)],
    pub lang: UiLang,
    pub tier: UiTier,
}
impl Widget for ReturnCard<'_> {
    fn render(self, area: Rect, b: &mut Buffer) {
        let a = area.intersection(b.area);
        let l = self.lang;
        let w = a.width.saturating_sub(2).min(52);
        let events: Vec<_> = self
            .events
            .iter()
            .filter(|(name, event)| {
                !name.is_empty()
                    && match event {
                        Event::Exit(n) => *n < self.history.recent_exits.len(),
                        Event::Output(s) | Event::Bell(s) | Event::Finished(s) => !s.is_empty(),
                    }
            })
            .take(4)
            .collect();
        let h = a
            .height
            .saturating_sub(2)
            .min(8 + events.len() as u16 + u16::from(self.history.resize_adapted));
        if w < 8 || h < 6 {
            return;
        }
        let x = a.right() - w - 2;
        let y = a.bottom() - h - 2;
        if self.tier == UiTier::T3 {
            for (px, py, ch) in (1..=w)
                .map(|i| (x + i, y + h, '▀'))
                .chain((1..h).map(|i| (x + w, y + i, '▌')))
            {
                b[(px, py)].set_char(ch).set_fg(SHADOW_FG);
            }
        }
        let mut c = Canvas(Rect::new(x, y, w, h), b, self.tier);
        c.panel(Rect::new(0, 0, w, h), ACC, CARD, false);
        let greeting = l.tr("Welcome back to", "С возвращением в");
        let title = format!("{greeting} {}", self.session);
        c.text(2, 1, &title, TXT, CARD, true);
        c.text(2, 2, self.away, DIM, CARD, false);
        for (i, (name, event)) in events
            .into_iter()
            .take(h.saturating_sub(7 + u16::from(self.history.resize_adapted)) as usize)
            .enumerate()
        {
            let (mark, color, what) = match event {
                Event::Output(s) => ("●", AMBER, s.to_string()),
                Event::Bell(s) => ("!", RED, s.to_string()),
                Event::Finished(s) => ("✓", GREEN, s.to_string()),
                Event::Exit(n) => {
                    let Some(exit) = self.history.recent_exits.get(*n) else {
                        continue;
                    };
                    let code = exit.code.map_or_else(
                        || l.tr("signal", "сигнал").into(),
                        |v| format!("{} {v}", l.tr("code", "код")),
                    );
                    let (icon, col) = if exit.code == Some(0) {
                        ("✓", GREEN)
                    } else {
                        ("✕", RED)
                    };
                    (
                        icon,
                        col,
                        format!("{} · {code}", l.tr("exited", "завершился")),
                    )
                }
            };
            let row = i as u16 + 4;
            c.text(2, row, mark, color, CARD, true);
            c.text(4, row, name, TXT, CARD, false);
            c.text(27.min(w / 2 + 1), row, &what, DIM, CARD, false);
        }
        if self.history.resize_adapted && h >= 9 {
            let size = format!("{}×{}", self.size.cols, self.size.rows);
            let adapted = l.tr("Layout adapted to", "Раскладка подстроена под");
            c.text(2, h - 4, &format!("{adapted} {size}"), DIM, CARD, false);
        }
        c.badge(2, h - 3, "Ctrl+B ↓");
        let show = l.tr("show these windows", "показать эти окна");
        let fade = l.tr(
            "fades away · any key dismisses",
            "исчезнет само · любая клавиша — сразу",
        );
        c.text(13, h - 3, show, DIM, CARD, false);
        c.text(2, h - 2, fade, FAINT, CARD, false);
    }
}
/// Only an SSH transport supplies a host. Never construct commands from session names.
pub struct Detached<'a> {
    pub lang: UiLang,
    pub name: &'a str,
    pub desktops: usize,
    pub windows: usize,
    pub ssh_host: Option<&'a str>,
}
impl Detached<'_> {
    fn parts(&self) -> [String; 6] {
        let l = self.lang;
        let name = self.name.replace(char::is_control, " ");
        let host = self.ssh_host.filter(|h| {
            !h.is_empty()
                && !h.starts_with('-')
                && h.chars()
                    .all(|v| v.is_ascii_alphanumeric() || ".-_:@".contains(v))
        });
        [
            format!("{} {}.", l.tr("Detached from", "Отключено от"), name.trim()),
            format!(
                "{} {}.",
                l.tr("Session running:", "Сессия работает:"),
                counts(l, self.desktops, self.windows, ", ")
            ),
            l.tr("Return: ", "Вернуться: ").into(),
            "vibemux".into(),
            host.map_or("", |_| {
                l.tr(" · from another machine: ", " · с другой машины: ")
            })
            .into(),
            host.map_or_else(String::new, |h| format!("ssh {h} -t vibemux")),
        ]
    }
    pub fn render(&self, tier: UiTier, a: Rect, b: &mut Buffer) {
        let mut c = Canvas(a.intersection(b.area), b, tier);
        let [title, status, label, cmd, remote, ssh] = self.parts();
        c.text(0, 0, "◆ ", ACC, BG, true);
        let end = c.text(2, 0, &title, TXT, BG, true);
        c.text(end + 1, 0, &status, DIM, BG, false);
        let mut x = 2;
        for (text, fg, bold) in [
            (label, DIM, false),
            (cmd, TXT, true),
            (remote, DIM, false),
            (ssh, TXT, false),
        ] {
            x = c.text(x, 1, &text, fg, BG, bold);
        }
    }
}
impl std::fmt::Display for Detached<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c, d, e, g] = self.parts();
        write!(f, "◆ {a} {b}\n  {c}{d}{e}{g}")
    }
}
pub fn connection_message(lang: UiLang, hh_mm: &str) -> String {
    format!(
        "{} {hh_mm} · {}…",
        lang.tr("Connection lost at", "Связь потеряна в"),
        lang.tr("reconnecting", "переподключение")
    )
}
pub fn connection_lost(area: Rect, tier: UiTier, lang: UiLang, hh_mm: &str) -> LayerSurface {
    let text = connection_message(lang, hh_mm);
    let width = area.width.min(text.chars().count() as u16 + 4);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + area.height.saturating_sub(3),
        width,
        area.height.min(1),
    );
    let mut cells = Buffer::empty(Rect::new(0, 0, width, rect.height));
    if !rect.is_empty() {
        let style = if tier == UiTier::T3 {
            Style::default().fg(BG).bg(AMBER)
        } else {
            Style::default().add_modifier(Modifier::REVERSED)
        }
        .add_modifier(Modifier::BOLD);
        cells.set_stringn(0, 0, format!("  {text}  "), width as usize, style);
    }
    LayerSurface {
        id: 0x4c4f5354,
        rect,
        cells,
        layer: CompositorLayer::Overlay,
        exclusive_zone: Default::default(),
        opacity_dim: false,
    }
}

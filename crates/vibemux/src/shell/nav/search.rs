#![deny(unsafe_code)]
//! Client-owned Ctrl+B Space overlay. Rebuild results from the current
//! shell snapshot; only activation emits an intent.
use super::launcher::{LaunchAction, Launcher};
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::ShellAction,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Span,
};
use vibe_mux::protocol::WindowId;
use vibe_tui_kit::{
    UiLang, UiTier,
    theme::{mix_color, palette::*},
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Windows,
    Desktops,
    Sessions,
    Commands,
    Grids,
    Text,
    Settings,
    Launch,
}
mod scope;
pub use scope::Intent;
pub(crate) use scope::options;
pub struct Item {
    /// Display name, optional annotation and command working directory, tab-separated.
    pub name: String,
    pub preview: String,
    pub intent: Intent,
}
#[derive(Clone)]
pub(super) struct Hit {
    pub group: &'static str,
    pub label: String,
    pub preview: String,
    pub intent: Intent,
    pub pinned: bool,
    pub kind: &'static str,
    pub badge: String,
    pub local: bool,
}

#[derive(Default)]
pub struct Search {
    pub launcher: Launcher,
    scope: Scope,
    query: String,
    selected: usize,
    action: Option<usize>,
    hits: Vec<Hit>,
    sessions: bool,
}
impl Item {
    #[rustfmt::skip]
    pub fn window(id: WindowId, title: &str, path: &str, grid: Option<&vibe_mux::term::Grid>) -> Self {
        let mut lines: Vec<_> = grid.into_iter().flat_map(|g| g.rows.iter().rev())
            .map(|r| r.cells.iter().map(|c| c.text.as_str()).collect::<String>().trim_end().to_owned())
            .skip_while(String::is_empty).take(10).collect();
        lines.reverse();
        Self { name: format!("{title}\t\t{path}"), preview: lines.join("\n"), intent: Intent::Window(id) }
    }
}
impl Search {
    pub fn set(&mut self, scope: Scope, query: &str, items: &[Item], l: UiLang) {
        self.scope = scope;
        self.query = query.into();
        self.selected = 0;
        self.refresh(items, l);
    }

    /// Also call after a cache publication, locale change or filter toggle.
    pub fn refresh(&mut self, items: &[Item], l: UiLang) {
        self.action = None;
        self.hits.clear();
        self.sessions = self.scope == Scope::Sessions
            || items.iter().any(|i| matches!(i.intent, Intent::Session(_)));
        let needle = self.query.to_lowercase();
        let launch = self.scope == Scope::Launch;
        if launch {
            self.launcher.append(
                &mut self.hits,
                l,
                &needle,
                needle.is_empty() && !self.launcher.picking,
            );
        }
        for scope in &[
            Scope::Windows,
            Scope::Text,
            Scope::Desktops,
            Scope::Sessions,
            Scope::Commands,
            Scope::Grids,
            Scope::Settings,
        ] {
            let related =
                launch && !needle.is_empty() && matches!(scope, Scope::Windows | Scope::Grids);
            if !related && self.scope != Scope::All && self.scope != *scope {
                continue;
            }
            for item in items {
                let source = item.intent.scope();
                if source != *scope
                    && !(self.scope == Scope::Settings
                        && *scope == Scope::Settings
                        && source == Scope::Commands)
                    && !(source == Scope::Windows && *scope == Scope::Text)
                {
                    continue;
                }
                let named = item.name.to_lowercase().contains(&needle)
                    || (matches!(
                        item.intent,
                        Intent::Command(ShellAction::RibbonAction("select-desktop"))
                    ) && l
                        .tr("Select desktop", "Выбрать стол")
                        .to_lowercase()
                        .contains(&needle));
                let matches = if source == Scope::Windows {
                    // Annotated summaries are indexed separately from their text snippets.
                    let live = item.name.contains("\t\t");
                    match scope {
                        Scope::Text => {
                            (self.scope == Scope::Text || (live && !named))
                                && item.preview.to_lowercase().contains(&needle)
                        }
                        _ => {
                            named
                                || (!live || launch)
                                    && item.preview.to_lowercase().contains(&needle)
                        }
                    }
                } else {
                    named || item.preview.to_lowercase().contains(&needle)
                };
                if matches {
                    self.hits.push(Hit {
                        group: if *scope == Scope::Text {
                            l.tr("Window text", "Текст в окнах")
                        } else {
                            scope.name(l)
                        },
                        label: item.name.split('\t').next().unwrap_or_default().into(),
                        kind: "",
                        local: false,
                        badge: item.name.split_once('\t').map_or("", |(_, b)| b).into(),
                        preview: item.preview.clone(),
                        intent: match item.intent {
                            Intent::WindowText(id) => Intent::Window(id),
                            _ => item.intent.clone(),
                        },
                        pinned: false,
                    });
                }
            }
        }
        if self.scope == Scope::All {
            self.launcher.append(&mut self.hits, l, &needle, false);
        }
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }

    pub(crate) fn first_run(&self) -> bool {
        self.hits.first().is_some_and(|r| r.kind == "shell")
    }
    pub fn step(&mut self, delta: isize) {
        let (index, count) = match &mut self.action {
            Some(i) => (i, LaunchAction::choices(false).len()),
            None => (&mut self.selected, self.hits.len()),
        };
        *index = index
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1));
    }
    pub fn activate(&self) -> Option<Intent> {
        let hit = self.hits.get(self.selected)?;
        if let (Some(i), Intent::Launch(key, _)) = (self.action, &hit.intent) {
            return Some(Intent::Launch(
                key.clone(),
                LaunchAction::choices(hit.pinned)[i],
            ));
        }
        Some(hit.intent.clone())
    }

    /// Composite over a snapshot of the live scene, including the slim bar.
    pub fn compose(&self, desktop: Buffer, tier: UiTier, l: UiLang) -> Buffer {
        let rect = desktop.area;
        let overlay = self.surface(rect.width, rect.height, tier, l);
        let base = LayerSurface {
            id: 0,
            rect,
            cells: desktop,
            layer: CompositorLayer::Background,
            exclusive_zone: Default::default(),
            opacity_dim: false,
        };
        crate::compositor::Compositor::new(tier).compose(
            rect.width,
            rect.height,
            &[],
            &[base, overlay],
        )
    }
    pub fn surface(&self, width: u16, height: u16, tier: UiTier, l: UiLang) -> LayerSurface {
        let launch = self.scope == Scope::Launch;
        let w = width.min(if launch { 108 } else { 100 });
        let h = height.min(if launch { 33 } else { 28 });
        let mut cells = Buffer::empty(Rect::new(0, 0, w, h));
        let mut p = Paint {
            b: &mut cells,
            tier,
            l,
            w,
            h,
        };
        if w >= 8 && h >= 4 {
            p.panel(Rect::new(0, 0, w, h), FAINT, CARD);
            self.paint(&mut p, launch);
        }
        LayerSurface {
            id: 0x53454152,
            layer: CompositorLayer::Overlay,
            rect: Rect::new((width - w) / 2, (height - h).div_ceil(2), w, h),
            exclusive_zone: Default::default(),
            cells,
            opacity_dim: true,
        }
    }

    pub(crate) fn add_favorite_rect(&self, a: Rect, l: UiLang) -> Option<Rect> {
        if self.scope != Scope::Launch
            || !self.query.is_empty()
            || self.launcher.picking
            || a.height < 33
            || a.width < 90
        {
            return None;
        }
        self.launcher
            .add_rect(&self.hits, self.selected, a.width, l)
    }
    pub(crate) fn launch_footer_row(&self, a: Rect, l: UiLang) -> Option<u16> {
        (self.query.is_empty() && a.height >= 8 && a.width >= 8).then(|| {
            if a.height >= 33 && a.width >= 90 {
                self.launcher.footer_row(&self.hits, l)
            } else {
                6
            }
        })
    }
    fn paint(&self, p: &mut Paint, launch: bool) {
        let (w, h, l) = (p.w, p.h, p.l);
        let gallery = launch && self.query.is_empty() && !self.launcher.picking;
        p.panel(Rect::new(2, 1, w - 4, 3), ACC, CARD2);
        p.text(4, 2, "⌕", ACC, CARD2, true);
        let limit = if w < 65 {
            w - 3
        } else if launch {
            w - 34
        } else {
            w - 24
        };
        if w >= 65 {
            if launch {
                p.text(limit, 2, self.launcher.filter(l), TEAL, SEL, true);
                p.text(w - 14, 2, "Ctrl+B a", FAINT, CARD2, false);
            } else {
                p.text(limit, 2, "Ctrl+B Space", FAINT, CARD2, false);
            }
        }
        let end = p.clip(7, 2, &self.query, limit.saturating_sub(8), TXT, CARD2, true);
        if end < limit {
            p.text(end, 2, "▏", ACC, CARD2, false);
        }
        if gallery {
            p.clip(
                8,
                2,
                l.tr(
                    "What to launch? Name, command or «:» for arguments",
                    "Что запустить? Имя, команда или «:» для аргументов",
                ),
                limit.saturating_sub(9),
                FAINT,
                CARD2,
                false,
            );
        }
        if h < 8 {
            return;
        }
        let mut x = 3;
        for s in scope::SCOPES {
            if s == Scope::Sessions && !self.sessions {
                continue;
            }
            x = if self.scope == s {
                p.text(x, 5, &format!(" {} ", s.name(l)), BG, ACC, true) + 2
            } else {
                p.text(x, 5, s.name(l), DIM, CARD, false) + 3
            };
        }
        if gallery && h >= 33 && w >= 90 {
            self.launcher.gallery(p, &self.hits, self.selected);
        } else {
            self.results(p, launch);
            if gallery {
                p.text(3, 6, self.launcher.toggle_label(l), TEAL, CARD, false);
            }
        }
        let hints = if gallery && self.first_run() {
            l.tr(
                "Enter — open terminal · ←→↑↓ select · P — favorite · Tab — actions · Esc",
                "Enter — открыть терминал · ←→↑↓ выбор · P — в избранное · Tab — действия · Esc",
            )
        } else if self.launcher.picking {
            l.tr("Enter — pin to Favorites", "Enter — закрепить в избранном")
        } else if gallery {
            l.tr("←→↑↓ select · Enter — open in new window · Tab — actions · Ctrl+B a or «+» on the top bar","←→↑↓ выбор · Enter — открыть в новом окне · Tab — действия · Ctrl+B a или «+» в верхней строке")
        } else if launch {
            l.tr(
                "↑↓ select · Enter — open · Tab — actions · «:» — arguments · Esc",
                "↑↓ выбор · Enter — открыть · Tab — действия · «:» — аргументы · Esc",
            )
        } else {
            l.tr(
                "↑↓ — select · Enter — open · Tab — scope · Esc — close",
                "↑↓ — выбор · Enter — открыть · Tab — раздел · Esc — закрыть",
            )
        };
        p.text(3, h - 2, hints, DIM, CARD, false);
        if let (Some(i), Some(hit)) = (self.action, self.hits.get(self.selected)) {
            self.launcher.actions(p, hit, i);
        }
    }

    fn results(&self, p: &mut Paint, launch: bool) {
        let l = p.l;
        let Some(hit) = self.hits.get(self.selected) else {
            p.text(3, 7, l.tr("No matches", "Нет совпадений"), DIM, CARD, false);
            return;
        };
        let lw = if p.w < 70 {
            p.w - 4
        } else if launch {
            p.w / 2
        } else {
            p.w / 2 + 2
        };
        let mut start = self.selected;
        let mut used = 2;
        while start > 0 {
            used += 1 + u16::from(self.hits[start].group != self.hits[start - 1].group);
            if used > p.h.saturating_sub(9) {
                break;
            }
            start -= 1;
        }
        let mut y = 7;
        let mut last = "";
        for (i, r) in self.hits.iter().enumerate().skip(start) {
            if y >= p.h - 2 {
                break;
            }
            if r.group != last {
                last = r.group;
                p.clip(3, y, &last.to_uppercase(), lw - 1, FAINT, CARD, true);
                y += 1;
            }
            if y >= p.h - 2 {
                break;
            }
            let sel = i == self.selected;
            let bg = if sel { SEL } else { CARD };
            if sel {
                p.text(2, y, &" ".repeat(lw as usize), TXT, bg, false);
                p.text(2, y, "▌", ACC, bg, false);
            }
            let plain = r.group == l.tr("Window text", "Текст в окнах")
                || matches!(r.intent, Intent::Command(_));
            let icon = match r.intent {
                Intent::Window(_) if hit_path(r).is_some() => "▸",
                Intent::Window(_) | Intent::WindowText(_) => "≡",
                Intent::Grid(_) => "◳",
                Intent::Desktop(_) => "◫",
                Intent::Setting(_) => "⚙",
                Intent::Command(_) => "▸",
                Intent::Launch(..) if r.local => "◆",
                _ => "▸",
            };
            p.text(
                4,
                y,
                icon,
                if !launch {
                    TXT
                } else if r.local {
                    ACC
                } else {
                    DIM
                },
                bg,
                true,
            );
            let mut end = lw + 1;
            let badge = r.badge.split('\t').next().unwrap_or_default();
            if !badge.is_empty() && width(badge) < lw / 2 {
                end -= width(badge);
                p.text(end, y, badge, DIM, bg, false);
            }
            if !r.kind.is_empty() && end > 29 {
                p.text(
                    24,
                    y,
                    r.kind,
                    if r.kind == "tui" { TEAL } else { DIM },
                    bg,
                    false,
                );
                end = 24;
            }
            let left = if plain { 4 } else { 6 };
            p.clip(
                left,
                y,
                &r.label,
                end.saturating_sub(left + 1),
                TXT,
                bg,
                sel,
            );
            y += 1;
        }
        let x = lw + 5;
        if p.w < 70 {
            return;
        }
        for y in 7..p.h - 2 {
            p.text(x - 2, y, "│", FAINT, CARD, false);
        }
        if !hit.kind.is_empty() {
            self.launcher.preview(p, x, hit);
        } else {
            let end = p.text(x, 7, &hit.label, DIM, CARD, false);
            if let Some(path) = hit_path(hit) {
                p.text(end, 7, &format!(" · {path}"), DIM, CARD, false);
            }
            for (y, line) in (9..p.h - 2).zip(hit.preview.lines()) {
                let (body, status) = line
                    .split_once("FAILED")
                    .map_or((line, ""), |(s, _)| (s, &line[s.len()..]));
                let bg = if !self.query.is_empty()
                    && body.to_lowercase().contains(&self.query.to_lowercase())
                {
                    SEL
                } else {
                    CARD
                };
                let fg = match body.as_bytes().first() {
                    Some(b'-') => RED,
                    Some(b'+') => GREEN,
                    _ if body.starts_with("@@") => TEAL,
                    _ if body.starts_with("failures:") => RED,
                    _ => TXT,
                };
                let end = p.text(x, y, body, fg, bg, false);
                if let Some(prefix) = body.strip_suffix(" ok") {
                    p.text(x + width(prefix) + 1, y, "ok", GREEN, bg, false);
                }
                if !status.is_empty() {
                    let end = p.text(end, y, "FAILED", RED, CARD, false);
                    p.text(end, y, &status[6..], TXT, CARD, false);
                }
            }
        }
        if !launch && !self.query.is_empty() {
            highlight(
                p.b,
                Rect::new(x, 7, p.w - x - 1, p.h.saturating_sub(9)),
                &self.query.to_lowercase(),
            );
        }
    }
}

fn hit_path(hit: &Hit) -> Option<&str> {
    hit.badge.split_once('\t').map(|(_, path)| path)
}
pub(super) fn width(s: &str) -> u16 {
    Span::raw(s).width().min(u16::MAX as usize) as u16
}

pub(super) fn shadow(b: &mut Buffer, r: Rect) {
    for (x, y) in (r.x + 1..=r.right())
        .map(|x| (x, r.bottom()))
        .chain((r.y + 1..r.bottom()).map(|y| (r.right(), y)))
    {
        if let Some(c) = b.cell_mut((x, y)) {
            c.bg = mix_color(c.bg, BLACK, 0.38);
        }
    }
}

pub(super) struct Paint<'a> {
    pub b: &'a mut Buffer,
    pub tier: UiTier,
    pub l: UiLang,
    pub w: u16,
    pub h: u16,
}
impl Paint<'_> {
    pub fn text(&mut self, x: u16, y: u16, s: &str, fg: Color, bg: Color, bold: bool) -> u16 {
        self.clip(x, y, s, self.w.saturating_sub(x + 1), fg, bg, bold)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn clip(
        &mut self,
        x: u16,
        y: u16,
        s: &str,
        n: u16,
        fg: Color,
        bg: Color,
        bold: bool,
    ) -> u16 {
        if y >= self.h || x >= self.w || n == 0 {
            return x;
        }
        let mut style = Style::default();
        if self.tier == UiTier::T3 {
            style = style.fg(fg).bg(bg).remove_modifier(Modifier::BOLD);
            if bold {
                style = style.add_modifier(Modifier::BOLD);
            }
        }
        self.b.set_stringn(x, y, s, n as usize, style).0
    }
    pub fn panel(&mut self, r: Rect, fg: Color, bg: Color) {
        for y in r.y..r.bottom() {
            let (left, mid, right) = if y == r.y {
                ("╭", "─", "╮")
            } else if y + 1 == r.bottom() {
                ("╰", "─", "╯")
            } else {
                ("│", " ", "│")
            };
            self.clip(r.x, y, left, 1, fg, bg, false);
            self.clip(r.right() - 1, y, right, 1, fg, bg, false);
            self.clip(
                r.x + 1,
                y,
                &mid.repeat(r.width as usize - 2),
                r.width - 2,
                if mid == " " { TXT } else { fg },
                bg,
                false,
            );
        }
    }
}

// Match rendered cells, not byte offsets: wide glyphs and clipped lines
// must not spill the accent into the list or frame.
fn highlight(b: &mut Buffer, a: Rect, needle: &str) {
    let style = Style::default().add_modifier(Modifier::BOLD);
    for y in a.y..a.bottom() {
        let mut text = String::new();
        let mut columns = Vec::new();
        let mut next = 0;
        for x in a.x..a.right() {
            if x < next {
                continue;
            }
            let raw = b[(x, y)].symbol();
            next = x.saturating_add(ratatui_core::text::Span::raw(raw).width() as u16);
            let symbol = raw.to_lowercase();
            columns.extend(std::iter::repeat_n(x, symbol.len()));
            text.push_str(&symbol);
        }
        for (i, _) in text.match_indices(needle) {
            for &x in &columns[i..i + needle.len()] {
                b[(x, y)].set_style(style);
            }
        }
    }
}

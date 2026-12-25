//! Local navigation only. Desktop indices are zero-based within a session.
use super::windows::{Grid, NavIntent, WindowCard};
use crate::{
    compositor::{CompositorLayer, LayerSurface, SurfaceSnapshot},
    input::{KeyCode as K, KeyEvent, KeyEventKind},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::Widget,
};
use vibe_mux::protocol::SessionId;
use vibe_tui_kit::{UiLang, UiTier, UiTokens, widgets::ModalFrame};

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
    pub(super) fn row(self, b: &mut Buffer, y: u16, text: &str, style: Style) {
        self.label(
            b,
            Rect::new(2, y, self.width.saturating_sub(4), 1),
            text,
            style,
        );
    }
    pub(super) fn frame(self, id: u64, title: &str) -> LayerSurface {
        let rect = Rect::new(0, 0, self.width, self.height);
        let mut cells = Buffer::empty(rect);
        ModalFrame {
            tier: self.tier,
            title,
        }
        .render(rect, &mut cells);
        self.row(
            &mut cells,
            self.height.saturating_sub(2),
            self.lang.tr(
                "Arrows: select    Enter: open    Esc: cancel",
                "Стрелки: выбор    Enter: открыть    Esc: отмена",
            ),
            self.tokens().slim_bar,
        );
        LayerSurface {
            id,
            layer: CompositorLayer::Overlay,
            rect,
            exclusive_zone: Default::default(),
            cells,
            opacity_dim: false,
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
fn top(v: View, multiple: bool) -> u16 {
    2 + u16::from(multiple) * 2 + v.height / 3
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
        if let Some(i) = self.window {
            let grid = Grid::new(v, top(v, multiple), items.len());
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
        let mut layer = v.frame(3, v.lang.tr("All desktops", "Все столы"));
        let b = &mut layer.cells;
        let Some(s) = sessions.get(self.session) else {
            return layer;
        };
        let multiple = sessions.len() > 1;
        let mut y = 1;
        if multiple {
            let count = sessions.len().min((v.width / 18).max(1) as usize);
            let start = self.session.saturating_sub(count - 1);
            let w = v.width.saturating_sub(4) / count as u16;
            for (i, item) in sessions.iter().skip(start).take(count).enumerate() {
                let style = if start + i == self.session {
                    v.tokens().selection.add_modifier(if self.sessions_focused {
                        Modifier::REVERSED
                    } else {
                        Modifier::BOLD
                    })
                } else {
                    v.tokens().slim_bar
                };
                v.label(b, Rect::new(2 + i as u16 * w, y, w, 1), item.name, style);
            }
            y += 2;
        }
        let n = s.desktops.len();
        let selected = self.desktop.min(n);
        let count = (v.width / 23).max(2) as usize;
        let start = selected
            .saturating_sub(count - 2)
            .min(n.saturating_sub(count - 1));
        let w = v.width.saturating_sub(2) / (n + 1).min(count) as u16;
        let h = v.height / 3;
        for (i, d) in s.desktops.iter().skip(start).take(count - 1).enumerate() {
            let r = Rect::new(1 + i as u16 * w, y, w.saturating_sub(1), h);
            v.card(b, r, d.title, start + i == selected, d.snapshot);
        }
        let add = Rect::new(1 + n.min(count - 1) as u16 * w, y, w.saturating_sub(1), h);
        ModalFrame {
            tier: v.tier,
            title: v.lang.tr("+ New desktop", "+ Новый стол"),
        }
        .render(add, b);
        if selected == n {
            b.set_style(add, v.tokens().selection.add_modifier(Modifier::REVERSED));
        }
        if let Some(d) = s.desktops.get(selected) {
            let grid = Grid::new(v, top(v, multiple), d.windows.len());
            grid.draw(v, b, d.windows, self.window, false);
        }
        layer
    }
}

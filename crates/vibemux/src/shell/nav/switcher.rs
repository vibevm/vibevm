use super::{
    desktops::View,
    windows::{NavIntent, WindowCard},
};
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers},
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier, widgets::Widget};
use vibe_tui_kit::widgets::{ModalFrame, Scrim};

/// The caller supplies the frozen MRU order, current window first.
pub struct Switcher<'a> {
    mru: &'a [WindowCard<'a>],
    index: usize,
    enhanced: bool,
}
impl<'a> Switcher<'a> {
    /// The opening Tab has already advanced once.
    pub fn new(mru: &'a [WindowCard<'a>], enhanced: bool) -> Self {
        Self {
            mru,
            index: usize::from(mru.len() > 1),
            enhanced,
        }
    }
    pub fn key(&mut self, key: KeyEvent) -> Option<NavIntent> {
        let release = key.kind == KeyEventKind::Release;
        if release && !(self.enhanced && matches!(key.code, K::Tab | K::BackTab)) {
            return None;
        }
        let n = self.mru.len().max(1);
        match key.code {
            K::Esc => return Some(NavIntent::Dismiss),
            K::Enter | K::Tab | K::BackTab if release || key.code == K::Enter => {
                return self.mru.get(self.index).map(WindowCard::activate);
            }
            K::BackTab | K::Left => self.index = (self.index + n - 1) % n,
            K::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.index = (self.index + n - 1) % n
            }
            K::Tab | K::Right => self.index = (self.index + 1) % n,
            _ => {}
        }
        None
    }
    pub fn render(&self, v: View, background: &Buffer) -> LayerSurface {
        let rect = Rect::new(0, 0, v.width, v.height);
        let mut cells = if background.area == rect {
            background.clone()
        } else {
            Buffer::empty(rect)
        };
        Scrim { tier: v.tier }.render(rect, &mut cells);
        let rows = self
            .mru
            .len()
            .clamp(1, 8)
            .min((v.height.saturating_sub(6) / 2) as usize);
        let w = v.width.saturating_sub(6).min(68);
        let h = (rows as u16 * 2 + 4).min(v.height);
        let modal = Rect::new((v.width - w) / 2, (v.height - h) / 2, w, h);
        let inner = ModalFrame {
            tier: v.tier,
            title: v.lang.tr("Switcher", "Переключатель"),
        }
        .render_inner(modal, &mut cells);
        let start = (self.index + 1).saturating_sub(rows);
        for (i, item) in self.mru.iter().skip(start).take(rows).enumerate() {
            let active = start + i == self.index;
            let r = Rect::new(inner.x, inner.y + i as u16 * 2, inner.width, 1);
            let style = if active {
                v.tokens().selection.add_modifier(Modifier::BOLD)
            } else {
                v.tokens().overlay
            };
            cells.set_style(r, style);
            let marker = if active { ">" } else { " " };
            let badge = if item.minimized {
                v.lang.tr("[Restore] ", "[Восстановить] ")
            } else {
                ""
            };
            v.label(
                &mut cells,
                r,
                &format!(" {marker}  {badge}{}", item.title),
                style,
            );
        }
        let footer = Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1);
        v.label(
            &mut cells,
            footer,
            v.lang.tr(
                " Tab / Shift+Tab: cycle    Enter: open    Esc: cancel",
                " Tab / Shift+Tab: выбор    Enter: открыть    Esc: отмена",
            ),
            v.tokens().slim_bar,
        );
        LayerSurface {
            id: 5,
            layer: CompositorLayer::Overlay,
            rect,
            exclusive_zone: Default::default(),
            cells,
            opacity_dim: false,
        }
    }
}

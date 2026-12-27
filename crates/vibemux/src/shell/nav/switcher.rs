#![deny(unsafe_code)]
use super::{
    desktops::View,
    windows::{Details, Info, NavIntent, WindowCard},
};
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers},
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier, text::Line};
use vibe_tui_kit::theme::{mix_color, palette::*};

/// The caller supplies the frozen MRU order, current window first.
pub struct Switcher<'a> {
    mru: &'a [WindowCard<'a>],
    index: usize,
    enhanced: bool,
    query: Option<(&'a vibe_mux::model::OptionStore, &'a str)>,
}
impl<'a> Switcher<'a> {
    /// The opening Tab has already advanced once.
    pub fn new(mru: &'a [WindowCard<'a>], enhanced: bool) -> Self {
        Self {
            mru,
            index: usize::from(mru.len() > 1),
            enhanced,
            query: None,
        }
    }
    pub(crate) fn matching(
        mut self,
        options: &'a vibe_mux::model::OptionStore,
        needle: &'a str,
    ) -> Self {
        self.query = Some((options, needle));
        if let Some(i) = self
            .mru
            .iter()
            .position(|c| options.switch_match(c.title, needle).is_some())
        {
            self.index = i;
        }
        self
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
        self.render_with(v, background, &|_| Info::default())
    }
    /// Leave the desktop outside the panel to the compositor scrim.
    pub fn render_with(
        &self,
        v: View,
        _background: &Buffer,
        details: &Details<'_>,
    ) -> LayerSurface {
        let w = v.width.saturating_sub(4).min(92);
        let h = v.height.saturating_sub(2).min(17);
        let rect = Rect::new((v.width - w) / 2, (v.height - h) / 2, w, h);
        let mut layer = LayerSurface {
            id: 5,
            layer: CompositorLayer::Overlay,
            rect,
            exclusive_zone: Default::default(),
            cells: Buffer::empty(Rect::new(0, 0, rect.width, rect.height)),
            opacity_dim: true,
        };
        let b = &mut layer.cells;
        v.panel(b, Rect::new(0, 0, w, h), FAINT, CARD, false);
        if h < 17 || w < 20 {
            return layer;
        }
        let count = self.mru.len().min(((w - 3) / 15).min(5) as usize).max(1);
        let tw = ((w - 3) / count as u16 - 1).min(16);
        let left = (w + 1 - count as u16 * (tw + 1)) / 2;
        let start = (self.index + 1).saturating_sub(count);
        for (i, item) in self.mru.iter().skip(start).take(count).enumerate() {
            let info = details(item.id);
            let active = start + i == self.index;
            let x = left + i as u16 * (tw + 1);
            let bg = if active { SEL } else { CARD2 };
            v.panel(
                b,
                Rect::new(x, 2, tw, 9),
                if active { ACC } else { FAINT },
                bg,
                active,
            );
            let icon = info.symbol();
            let col = match icon {
                "◆" => BLUE,
                "≡" => AMBER,
                "$" => TEAL,
                "✎" => PINK,
                _ => GREEN,
            };
            // Break half-channel ties toward the panel rather than the accent.
            let tile = mix_color(bg, col, if active { 0.75 - f32::EPSILON } else { 0.45 });
            let mid = x + tw / 2;
            b.set_style(Rect::new(mid - 3, 4, 6, 3), v.paint(TXT, tile));
            v.put(
                b,
                mid - 1,
                5,
                3,
                &format!(" {icon}"),
                v.paint(BG, tile).add_modifier(Modifier::BOLD),
            );
            let center = |s: &str| x + (tw - (Line::raw(s).width() as u16).min(tw - 2)) / 2;
            let style = if active {
                v.paint(TXT, bg).add_modifier(Modifier::BOLD)
            } else {
                v.paint(DIM, bg)
            };
            let title = crate::shell::desktop::resize_ui::fit_title(item.title, tw - 2, v.tier);
            v.put(b, center(&title), 8, tw - 2, &title, style);
            if let Some((options, needle)) = self.query
                && let Some((range, spec)) = options.switch_match(&title, needle)
            {
                let x = center(&title) + Line::raw(&title[..range.start]).width() as u16;
                let width = Line::raw(&title[range]).width() as u16;
                let mut emphasis = ratatui_core::style::Style::default();
                for part in spec.split(',') {
                    emphasis = match part {
                        "bold" => emphasis.add_modifier(Modifier::BOLD),
                        "reverse" => emphasis.add_modifier(Modifier::REVERSED),
                        "underscore" => emphasis.add_modifier(Modifier::UNDERLINED),
                        "italics" => emphasis.add_modifier(Modifier::ITALIC),
                        _ if part.starts_with("fg=") => {
                            part[3..].parse().map_or(emphasis, |c| emphasis.fg(c))
                        }
                        _ if part.starts_with("bg=") => {
                            part[3..].parse().map_or(emphasis, |c| emphasis.bg(c))
                        }
                        _ => emphasis,
                    };
                }
                b.set_style(Rect::new(x, 8, width, 1), emphasis);
            }
            if item.minimized {
                let dock = "[Dock]";
                v.put(b, center(dock), 9, tw - 2, dock, v.paint(TEAL, bg));
            }
            if let Some((num, name)) = info.desktop {
                let label = format!("{num} {name}");
                v.put(b, center(&label), 11, tw - 2, &label, v.paint(DIM, CARD));
            }
        }
        if let Some(item) = self.mru.get(self.index) {
            let info = details(item.id);
            let x = v.put(
                b,
                3,
                13,
                w / 3,
                item.title,
                v.paint(TXT, CARD).add_modifier(Modifier::BOLD),
            ) + 2;
            let mut desc = String::new();
            if info.desktop.is_none() {
                v.put(
                    b,
                    3,
                    1,
                    w - 6,
                    v.lang.tr("Switcher", "Переключатель"),
                    v.paint(TXT, CARD).add_modifier(Modifier::BOLD),
                );
            }
            if let Some((num, name)) = info.desktop {
                desc = format!("· {} {num} · {name}", v.lang.tr("Desktop", "Стол"));
            }
            if item.minimized {
                desc += v.lang.tr(" · [Restore]", " · [Восстановить]");
            }
            if !info.subtitle().is_empty() {
                desc += &format!(" · {}", info.subtitle());
            }
            v.put(b, x, 13, w - x - 2, &desc, v.paint(DIM, CARD));
        }
        v.put(
            b,
            3,
            15,
            w - 5,
            v.lang.tr(
                "Tab — next · Shift+Tab — previous · Enter — open · Esc — cancel",
                "Tab — дальше · Shift+Tab — назад · Enter — открыть · Esc — отмена",
            ),
            v.paint(DIM, CARD),
        );
        layer
    }
}

#[test]
fn switcher_marks_truncated_titles() {
    use vibe_tui_kit::{UiLang, UiTier};
    let b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let cards = [WindowCard {
        id: vibe_mux::protocol::WindowId(1),
        title: "tail -f app.log",
        minimized: false,
        snapshot: &b,
    }];
    for (tier, expected) in [
        (UiTier::T3, "tail -f app.l…"),
        (UiTier::T0, "tail -f app..."),
    ] {
        let v = View {
            width: 120,
            height: 36,
            tier,
            lang: UiLang::En,
        };
        let layer = Switcher::new(&cards, false).render(v, &b);
        let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(expected), "{text}");
    }
}

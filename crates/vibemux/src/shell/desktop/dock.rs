//! The dock projects the selected desktop's restore list, not its open windows.
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::LayerHit,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Widget,
};
use vibe_mux::{
    protocol::WindowId,
    wm::{self, ArrangementIntention, DesktopIntention, ExclusiveZones, Size, SizeClass},
};
use vibe_tui_kit::{UiLang, UiTier, UiTokens, theme::palette::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockVisibility {
    Always,
    AutoHide,
    Off,
}

pub struct DockItem<'a> {
    pub icon: &'a str,
    pub title: &'a str,
    pub activity: bool,
}
pub struct DockView {
    pub surface: LayerSurface,
    pub hits: Vec<(wm::Rect, LayerHit)>,
}

pub fn dock<'a>(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    current: &ArrangementIntention,
    dock_visibility: DockVisibility,
    revealed: bool,
    describe: impl Fn(WindowId) -> DockItem<'a>,
) -> Option<DockView> {
    if area.is_empty()
        || current.minimized.is_empty()
        || !match dock_visibility {
            DockVisibility::Always => true,
            DockVisibility::AutoHide => revealed,
            DockVisibility::Off => false,
        }
    {
        return None;
    }
    let floating = matches!(current.desktop, DesktopIntention::Floating(_));
    let class = SizeClass::from_outer(Size {
        cols: area.width,
        rows: area.height,
    });
    if class == SizeClass::Tiny {
        return None;
    }
    let compact = class == SizeClass::Compact;
    let t = UiTokens::for_tier(tier);
    let bg = if floating { CARD } else { BAR };
    let base = if tier == UiTier::T3 {
        t.dock.fg(TXT).bg(bg)
    } else {
        t.dock
    };
    let muted = if tier == UiTier::T3 {
        base.fg(FAINT)
    } else {
        base
    };
    let label = Line::styled(
        if compact {
            ""
        } else {
            lang.tr(" Minimized ", " Свёрнутые ")
        },
        muted,
    );
    let chips: Vec<_> = current
        .minimized
        .iter()
        .map(|entry| {
            let item = describe(WindowId(entry.id));
            let text = if compact {
                format!(" {} ", item.icon)
            } else {
                format!(" {} {} ", item.icon, item.title)
            };
            let style = if tier == UiTier::T3 {
                base.bg(CARD2)
            } else {
                base
            };
            let mut spans = vec![Span::styled(text, style)];
            if item.activity {
                let mark = if tier == UiTier::T3 {
                    style.fg(AMBER)
                } else {
                    style
                };
                spans.push(Span::styled(" ●", mark.add_modifier(Modifier::BOLD)));
                spans.push(Span::styled(" ", style));
            }
            (entry.id, Line::from(spans))
        })
        .collect();
    let cap = u16::from(floating);
    let content = label.width()
        + chips
            .iter()
            .map(|(_, chip)| chip.width() + 1)
            .sum::<usize>()
        + usize::from(2 * cap);
    let width = if floating {
        content.min(area.width.into()) as u16
    } else {
        area.width
    };
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.bottom() - 1,
        width,
        1,
    );
    let mut cells = Buffer::empty(rect);
    cells.set_style(rect, base);
    let caps = if tier == UiTier::T3 {
        base.fg(bg).bg(BG)
    } else {
        base
    };
    if floating {
        Line::styled("▐", caps).render(Rect::new(rect.x, rect.y, 1, 1), &mut cells);
        Line::styled("▌", caps).render(Rect::new(rect.right() - 1, rect.y, 1, 1), &mut cells);
    }
    let mut x = rect.x + 1;
    let end = rect.right() - cap;
    let n = label.width() as u16;
    label.render(Rect::new(x, rect.y, n, 1), &mut cells);
    x += n;
    let mut hits = Vec::new();
    let count = chips.len();
    for (i, (id, chip)) in chips.into_iter().enumerate() {
        let share = usize::from(end.saturating_sub(x)) / (count - i);
        let w = if content <= usize::from(width) {
            chip.width()
        } else {
            chip.width().min(share.saturating_sub(1))
        } as u16;
        if w == 0 {
            continue;
        }
        chip.render(Rect::new(x, rect.y, w, 1), &mut cells);
        hits.push((wm::Rect::new(x, rect.y, w, 1), LayerHit::Dock(WindowId(id))));
        x += w + 1;
    }
    let hint = Line::styled(
        lang.tr("click to restore · Ctrl+B H", "клик — вернуть · Ctrl+B H"),
        muted,
    );
    let w = hint.width() as u16;
    if !floating && !compact && end.saturating_sub(x) > w + 3 {
        hint.render(Rect::new(end - w - 3, rect.y, w, 1), &mut cells);
    }
    Some(DockView {
        surface: LayerSurface {
            id: 0x914,
            layer: CompositorLayer::Bottom,
            rect,
            exclusive_zone: ExclusiveZones {
                bottom: u16::from(!floating),
                ..Default::default()
            },
            cells,
            opacity_dim: false,
        },
        hits,
    })
}

impl DockView {
    pub fn hover(&mut self, id: WindowId, tier: UiTier) {
        if let Some((r, _)) = self
            .hits
            .iter()
            .find(|(_, hit)| matches!(hit,LayerHit::Dock(i) if *i==id))
        {
            for x in r.x..r.x + r.width {
                let c = &mut self.surface.cells[(x, r.y)];
                if tier == UiTier::T3 {
                    c.bg = SEL;
                    if c.fg != AMBER {
                        c.fg = ACC;
                    }
                }
                c.modifier.insert(Modifier::BOLD);
            }
        }
    }
}

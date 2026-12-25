#![deny(unsafe_code)]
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
/// Live indicators supplied separately so static chip descriptions remain usable.
#[derive(Default)]
pub struct Badges {
    pub bell: bool,
    pub exit_code: Option<i32>,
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
    dock_with_badges(area, tier, lang, current, dock_visibility, revealed, |id| {
        (describe(id), Badges::default())
    })
}
pub fn dock_with_badges<'a>(
    area: Rect,
    tier: UiTier,
    lang: UiLang,
    current: &ArrangementIntention,
    dock_visibility: DockVisibility,
    revealed: bool,
    describe: impl Fn(WindowId) -> (DockItem<'a>, Badges),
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
            let (item, badges) = describe(WindowId(entry.id));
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
            let mut mark = |text: String, color| {
                let s = if tier == UiTier::T3 {
                    style.fg(color)
                } else {
                    style
                };
                spans.push(Span::styled(text, s.add_modifier(Modifier::BOLD)));
            };
            if badges.bell {
                mark(" ! ".into(), AMBER);
            }
            if let Some(code) = badges.exit_code {
                if code == 0 {
                    mark(" ✓0 ".into(), GREEN)
                } else {
                    mark(format!(" ×{code} "), RED)
                }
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
    let hint = Line::styled(
        lang.tr("click to restore · Ctrl+B H", "клик — вернуть · Ctrl+B H"),
        muted,
    );
    let show_hint = !floating && !compact && usize::from(end.saturating_sub(x)) > hint.width() + 10;
    let limit = if show_hint {
        end - hint.width() as u16 - 3
    } else {
        end
    };
    let count = chips.len();
    for (i, (id, chip)) in chips.into_iter().enumerate() {
        let rest = count - i - 1;
        let reserve = if rest == 0 {
            0
        } else {
            format!(" +{rest} ").len() + 1
        };
        if chip.width() + reserve > usize::from(limit.saturating_sub(x)) {
            let style = if tier == UiTier::T3 {
                base.fg(ACC).bg(CARD2)
            } else {
                base
            };
            cells.set_stringn(
                x,
                rect.y,
                format!(" +{} ", rest + 1),
                usize::from(limit.saturating_sub(x)),
                style.add_modifier(Modifier::BOLD),
            );
            break;
        }
        let w = chip.width() as u16;
        chip.render(Rect::new(x, rect.y, w, 1), &mut cells);
        hits.push((wm::Rect::new(x, rect.y, w, 1), LayerHit::Dock(WindowId(id))));
        x += w + 1;
    }
    let w = hint.width() as u16;
    if show_hint {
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
                    if !matches!(c.fg, AMBER | GREEN | RED) {
                        c.fg = ACC;
                    }
                }
                c.modifier.insert(Modifier::BOLD);
            }
        }
    }
}

impl DockView {
    pub fn focus(
        &mut self,
        event: Option<(u8, u16, u16)>,
        previous: Option<WindowId>,
        tier: UiTier,
    ) -> Option<WindowId> {
        let id = self.hits.iter().find_map(|(r, hit)| {
            let LayerHit::Dock(id) = *hit else {
                return None;
            };
            match event {
                Some((35 | 1, x, y)) if y == r.y && x >= r.x && x - r.x < r.width => Some(id),
                None if previous == Some(id) => Some(id),
                _ => None,
            }
        })?;
        self.hover(id, tier);
        Some(id)
    }
}

pub(crate) fn describe(p: &vibe_mux::model::Pane) -> (DockItem<'_>, Badges) {
    (
        DockItem {
            icon: "□",
            title: &p.title,
            activity: p.activity,
        },
        Badges {
            bell: p.bell,
            exit_code: p.exit_code,
        },
    )
}

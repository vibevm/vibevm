#![deny(unsafe_code)]
//! Desktop strip and an optional size-owner banner.
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    shell::host::Display,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::Span,
    widgets::Widget,
};
use vibe_mux::{
    protocol::{ClientId, ModelSnapshot, SessionId},
    wm::{ExclusiveZones, Size, SizeClass},
};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{CellGridView, GridCell, HudToast, TerminalPane},
};

pub struct Context<'a> {
    pub session: SessionId,
    pub client: ClientId,
    pub time: &'a str,
}

pub(super) fn width(s: &str) -> u16 {
    Span::raw(s).width().try_into().unwrap_or(u16::MAX)
}

// A styled run, clipped and painted by the kit's cell-grid widget. Preserve
// continuation columns so the adjacent run always starts at a cell boundary.
struct Run<'a> {
    symbols: Vec<&'a str>,
    style: Style,
}
impl CellGridView for Run<'_> {
    fn columns(&self) -> u16 {
        self.symbols.len() as u16
    }
    fn rows(&self) -> usize {
        1
    }
    fn cell(&self, x: u16, _: usize) -> Option<GridCell<'_>> {
        Some(GridCell {
            symbol: self.symbols[x as usize],
            style: self.style,
            hyperlink: None,
        })
    }
}
pub(super) fn label(b: &mut Buffer, tier: UiTier, area: Rect, text: &str, style: Style) {
    if area.is_empty() {
        return;
    }
    let mut symbols = Vec::with_capacity(area.width as usize);
    for (i, c) in text.char_indices() {
        let symbol = &text[i..i + c.len_utf8()];
        let n = width(symbol) as usize;
        if symbols.len() + n > area.width as usize {
            break;
        }
        if n == 0 || c.is_control() {
            continue;
        }
        symbols.push(symbol);
        symbols.resize(symbols.len() + n - 1, " ");
    }
    symbols.resize(area.width as usize, " ");
    TerminalPane {
        tier,
        grid: &Run { symbols, style },
    }
    .render(area, b);
}

fn surface(d: Display) -> LayerSurface {
    let rect = Rect::new(0, 0, d.width, d.height.min(1));
    LayerSurface {
        id: 1,
        layer: CompositorLayer::Top,
        rect,
        exclusive_zone: ExclusiveZones {
            top: 1,
            ..Default::default()
        },
        cells: Buffer::empty(rect),
        opacity_dim: false,
    }
}
pub fn notice(d: Display, message: &str) -> LayerSurface {
    let mut bar = surface(d);
    HudToast {
        tier: d.tier,
        message,
    }
    .render(bar.rect, &mut bar.cells);
    bar
}
fn clients(lang: UiLang, n: usize) -> String {
    let ru = match (n % 100, n % 10) {
        (11..=14, _) => "клиентов",
        (_, 1) => "клиент",
        (_, 2..=4) => "клиента",
        _ => "клиентов",
    };
    format!(
        "{n} {}",
        lang.tr(if n == 1 { "client" } else { "clients" }, ru)
    )
}

pub fn render(d: Display, model: &ModelSnapshot, ctx: Context<'_>) -> LayerSurface {
    render_with_mode(d, model, ctx, None)
}
#[derive(Clone, Copy)]
pub enum Mode {
    Floating,
    Tiled,
}
pub fn render_with_mode(
    d: Display,
    model: &ModelSnapshot,
    ctx: Context<'_>,
    desktop_mode: Option<Mode>,
) -> LayerSurface {
    live(d, model, ctx, desktop_mode, &mut vec![])
}
pub(crate) fn live(
    d: Display,
    model: &ModelSnapshot,
    ctx: Context<'_>,
    desktop_mode: Option<Mode>,
    hits: &mut Vec<(vibe_mux::wm::Rect, crate::input::LayerHit)>,
) -> LayerSurface {
    use crate::input::LayerHit;
    use vibe_mux::wm::Rect as R;
    use vibe_tui_kit::theme::palette::*;
    let Some(session) = model.sessions.get(&ctx.session) else {
        return notice(d, d.lang.tr("Desktop", "Стол"));
    };
    let active = session.active_window.and_then(|id| model.windows.get(&id));
    let locked = active.is_some_and(|w| w.memory.manual_size_lock);
    let owner = active.and_then(|window| {
        let sizing = window.sizing();
        let id = sizing.owner().filter(|id| *id != ctx.client)?;
        Some((&model.clients.get(&id)?.capabilities.label, sizing.size()))
    });
    let mut bar = surface(d);
    if bar.rect.is_empty() {
        return bar;
    }
    let mode = SizeClass::from_outer(Size {
        cols: d.width,
        rows: d.height,
    });
    let tiny = mode == SizeClass::Tiny;
    let t = UiTokens::for_tier(d.tier);
    let count = model
        .clients
        .values()
        .filter(|c| c.session == ctx.session)
        .count()
        .max(1);
    let mut right = ctx.time.to_string();
    if !tiny {
        if count > 1 {
            right = format!("{} · {right}", clients(d.lang, count));
        }
        {
            let badge = format!("{} · {right}", session.name);
            if width(&badge) <= d.width / 2 {
                right = badge;
            }
        }
    }
    let mut left = if tiny {
        "≡ Ctrl+B ".to_string()
    } else {
        format!(" ≡ Ctrl+B — {}  ", d.lang.tr("menu", "меню"))
    };
    if locked {
        left.push_str(if d.tier == UiTier::T3 {
            "🔒 "
        } else {
            "[!] "
        });
    }
    let mut start = width(&left).min(d.width);
    let end = d
        .width
        .saturating_sub(width(&right).saturating_add(1))
        .max(start);
    bar.cells.set_style(bar.rect, t.ribbon);
    let mut paint =
        |x, w, text: &str, style| label(&mut bar.cells, d.tier, Rect::new(x, 0, w, 1), text, style);
    let hint = left.trim_end();
    paint(0, width(hint).min(start), hint, t.slim_bar);
    let color = |fg| {
        if d.tier == UiTier::T3 {
            t.ribbon.fg(fg)
        } else {
            t.ribbon
        }
    };
    let bold = |s: Style| s.add_modifier(Modifier::BOLD);
    let icon = u16::from(!tiny);
    if !tiny && start >= 3 {
        paint(0, 3, "", t.ribbon);
    }
    if start > icon {
        paint(icon, 1, "≡", bold(color(ACC)));
    }
    paint(end, width(&right).min(d.width - end), &right, t.slim_bar);
    if let Some(kind) =
        desktop_mode.filter(|_| matches!(mode, SizeClass::Regular | SizeClass::Wide))
    {
        let chip = match kind {
            Mode::Floating => d.lang.tr("◱ Floating desktop", "◱ Плавающий стол"),
            Mode::Tiled => d.lang.tr("◫ Tiled desktop", "◫ Плиточный стол"),
        };
        let x = start.max(20);
        if x + width(chip) + 10 < end {
            paint(x, width(chip), chip, bold(color(TEAL)));
            start = x + width(chip) + 1;
        }
    }
    if matches!(mode, SizeClass::Regular | SizeClass::Wide) {
        start = start.max(38).min(end);
    }
    let available = end.saturating_sub(start.saturating_add(1));
    let links = &session.links;
    let current = links
        .iter()
        .position(|l| Some(l.window) == session.active_window)
        .unwrap_or(0);
    let min = if tiny { 3 } else { 6 };
    let shown = links.len().min((available / min) as usize);
    let first = current.saturating_sub(shown / 2).min(links.len() - shown);
    hits.push((R::new(0, 0, start, 1), LayerHit::Overlay(2)));
    let mut x = start;
    for (i, link) in links.iter().enumerate().skip(first).take(shown) {
        let begin = x;
        let selected = i == current;
        let mut mark = "";
        let mut failed = 0;
        for p in model.panes.values().filter(|p| p.window == link.window) {
            if p.exit_code.is_some_and(|c| c != 0) {
                failed += 1;
            }
            if p.bell {
                mark = "!";
            } else if p.activity && mark.is_empty() {
                mark = "●";
            }
        }
        let failure = format!("× {failed}");
        if failed > 0 {
            mark = &failure;
        }
        let slot = (end - x - 1) / ((first + shown - i) as u16);
        let gap = if slot >= 13 { 3 } else { 1 };
        let mark_w = width(mark).min(slot.saturating_sub(gap + if tiny { 1 } else { 3 }));
        paint(
            x,
            1,
            if selected { "◉" } else { "○" },
            if selected { color(ACC) } else { t.slim_bar },
        );
        x += 1;
        if !tiny {
            let mut name = (i + 1).to_string();
            if matches!(mode, SizeClass::Wide | SizeClass::Regular) {
                name.push(' ');
                name.push_str(
                    model
                        .windows
                        .get(&link.window)
                        .map(|w| w.name.as_str())
                        .filter(|n| !n.is_empty())
                        .unwrap_or(d.lang.tr("Desktop", "Стол")),
                );
            }
            x += 1;
            let n = width(&name).min(slot.saturating_sub(2 + gap + mark_w + u16::from(mark_w > 0)));
            paint(
                x,
                n,
                &name,
                if selected { bold(t.ribbon) } else { t.slim_bar },
            );
            x += n;
        }
        if mark_w > 0 {
            x += u16::from(!tiny);
            paint(
                x,
                mark_w,
                mark,
                if mark == "!" || failed > 0 {
                    bold(color(RED))
                } else {
                    color(AMBER)
                },
            );
            x += mark_w;
        }
        x += gap;
        hits.push((
            R::new(begin, 0, x - begin, 1),
            LayerHit::Tab(links[i].window),
        ));
    }
    if x + 2 <= end {
        paint(x, 1, "+", t.slim_bar);
        hits.push((R::new(x, 0, 1, 1), LayerHit::Overlay(1)));
    }
    if let Some((name, size)) = owner {
        let mut banner = super::resize_ui::owner_banner(bar.rect, d.tier, d.lang, name, size);
        let readonly = model
            .clients
            .get(&ctx.client)
            .is_some_and(|c| c.capabilities.read_only);
        if readonly || d.tier != UiTier::T3 {
            let msg = super::resize_ui::owner_message(d.width, d.lang, name, size, readonly);
            let style = if d.tier == UiTier::T3 {
                t.ribbon.fg(AMBER).bg(BG)
            } else {
                t.ribbon.add_modifier(Modifier::REVERSED)
            }
            .add_modifier(Modifier::BOLD);
            label(&mut banner.cells, d.tier, bar.rect, "", style);
            let x = d.width.saturating_sub(width(&msg)) / 2;
            label(
                &mut banner.cells,
                d.tier,
                Rect::new(x, 0, d.width - x, 1),
                &msg,
                style,
            );
        }
        if d.height > 1 {
            banner.rect.height = 2;
            banner.exclusive_zone.top = 2;
            banner.cells.area = banner.rect;
            banner.cells.content.extend(bar.cells.content);
        }
        return banner;
    }
    bar
}

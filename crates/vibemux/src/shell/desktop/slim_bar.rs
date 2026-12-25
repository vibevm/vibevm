//! Desktop strip and the single-row size-owner override.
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
    wm::ExclusiveZones,
};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{BarWidth, CellGridView, GridCell, HudToast, TerminalPane},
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
    use vibe_tui_kit::theme::palette::*;
    let Some(session) = model.sessions.get(&ctx.session) else {
        return notice(d, d.lang.tr("Desktop", "Стол"));
    };
    let active = session.active_window.and_then(|id| model.windows.get(&id));
    let locked = active.is_some_and(|w| w.memory.manual_size_lock);
    if let Some(window) = active.filter(|_| !locked) {
        let sizing = window.sizing();
        if let Some(owner) = sizing
            .owner()
            .filter(|id| *id != ctx.client)
            .and_then(|id| model.clients.get(&id))
        {
            let name = &owner.capabilities.label;
            let size = sizing.size();
            let lead = d.lang.tr("Size set by", "Размер задаёт");
            let hint = d
                .lang
                .tr("fit this terminal", "подстроить под этот терминал");
            let full = format!(
                "{lead} {name} · {}×{} · Ctrl+B r — {hint}",
                size.cols, size.rows
            );
            let short = format!("{lead} {name} · Ctrl+B r");
            return notice(
                d,
                if width(&full) <= d.width {
                    &full
                } else {
                    &short
                },
            );
        }
    }
    let mut bar = surface(d);
    if bar.rect.is_empty() {
        return bar;
    }
    let mode = BarWidth::classify(d.width);
    let tiny = mode == BarWidth::Tiny;
    let t = UiTokens::for_tier(d.tier);
    let count = model
        .clients
        .values()
        .filter(|c| c.session == ctx.session)
        .count();
    let mut right = ctx.time.to_string();
    if !tiny {
        right = format!("{} · {right}", clients(d.lang, count));
        if model.sessions.len() > 1 && mode != BarWidth::Compact {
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
    if let Some(kind) = desktop_mode.filter(|_| mode == BarWidth::Wide) {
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
    if mode == BarWidth::Wide {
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
    let mut x = start;
    for (i, link) in links.iter().enumerate().skip(first).take(shown) {
        let selected = i == current;
        let mut mark = "";
        for p in model.panes.values().filter(|p| p.window == link.window) {
            if p.bell {
                mark = "!";
                break;
            }
            if p.activity {
                mark = "●";
            }
        }
        let slot = (end - x - 1) / ((first + shown - i) as u16);
        let gap = if slot >= 13 { 3 } else { 1 };
        paint(
            x,
            1,
            if selected { "◉" } else { "○" },
            if selected { color(ACC) } else { t.slim_bar },
        );
        x += 1;
        if !tiny {
            let mut name = (i + 1).to_string();
            if matches!(mode, BarWidth::Wide | BarWidth::Regular) {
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
            let n = width(&name).min(slot - 2 - gap - 2 * width(mark));
            paint(
                x,
                n,
                &name,
                if selected { bold(t.ribbon) } else { t.slim_bar },
            );
            x += n;
        }
        if !mark.is_empty() {
            x += u16::from(!tiny);
            paint(
                x,
                1,
                mark,
                if mark == "!" {
                    bold(color(RED))
                } else {
                    color(AMBER)
                },
            );
            x += 1;
        }
        x += gap;
    }
    if x < end {
        paint(x, 1, "+", t.slim_bar);
    }
    bar
}

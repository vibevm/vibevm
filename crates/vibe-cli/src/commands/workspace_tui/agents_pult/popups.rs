#![deny(unsafe_code)]
use super::super::agents_stage::{
    Stage,
    layout::{Axis, Preset},
    menu::{Dialog, Item},
};
use super::*;
use crate::commands::tree::tui::ui::system::panel::{ChromePanelSpec, Panel};
use ratatui_core::text::Line;
#[path = "presets.rs"]
mod presets;
use presets::presets;
pub(super) fn panel(p: &mut Paint, r: Rect, title: &str, right: &str, role: Role) {
    let t = p.theme;
    let clean = |s: &str| super::super::agents_bridge::display_text(s, p.ascii, p.lang);
    Panel::paint_chrome(
        r,
        ChromePanelSpec {
            left_title: Line::styled(clean(&format!(" {title} ")), t.role_fg_bold(Role::Text)),
            right_title: (!right.is_empty())
                .then(|| Line::styled(clean(&format!(" {right} ")), t.role_fg(role))),
            bottom_right: None,
            border_style: t.role_fg(Role::Iris),
            bg: t.panel(),
            rounded: true,
            focused: true,
            inset_x: 0,
        },
        t,
        p.buf,
    );
}
pub(super) fn draw(st: &Stage, p: &mut Paint, a: Rect) -> bool {
    let Some(d) = &st.dialog else { return false };
    if a.width < 45 || a.height < 15 {
        return false;
    }
    let Some((_, item)) = d.rows.get(d.index) else {
        return false;
    };
    let name = st
        .layout
        .current()
        .map(|id| st.title(id).to_string())
        .unwrap_or_default();
    let l = p.lang;
    let chooser_open = d.rows.iter().any(|(_, v)| matches!(v, Item::Layout(_)));
    let (w,h,margin,dy,hint): (u16,u16,u16,u16,String) = match item {
        _ if chooser_open => (48,22,2,0,l.tr(
            "View: choose a layout from the ribbon; the current layout stays visible",
            "Вид: меню из «Вид ▾» в риббоне; текущая раскладка остаётся видна под меню",
        ).into()),
        Item::Action(_) if d.rows.iter().any(|(_,v)|matches!(v,Item::Action("agents.stop"))) => (
            43,23,3,2,format!("{} {name} {}",
                l.tr("Pane menu: right-click or Shift+F10 on","Меню окна: открыто правой кнопкой или Shift+F10 на окне"),
                l.tr("· dangerous actions in red with …","· опасное — красным и с «…»")),
        ),
        Item::Run(..)|Item::Slot(_) => (86,24,4,0,l.tr(
            "Presets: letter — select · $ — shell command, runs after Enter · F7 — new preset",
            "Заготовки: буква — выбрать · $ — команда оболочки, выполнится в окне агента после Enter · F7 — новая заготовка",
        ).into()),
        _=>return false,
    };
    let t = p.theme;
    let top = if chooser_open && a.y >= 3 && a.bottom() + 3 <= p.buf.area.bottom() {
        a.y - 3
    } else {
        a.y
    };
    let h = h.min(a.bottom() - top);
    let w = w.min(a.width);
    let r = Rect::new(
        a.x + a.width - w - margin.min(a.width - w),
        (top + dy).min(a.bottom() - h),
        w,
        h,
    );
    p.buf
        .set_style(Rect::new(a.x, top, a.width, a.bottom() - top), t.dim());
    let shadow = Rect::new(r.x + 1, r.y + 1, w, h).intersection(a);
    p.clear(shadow);
    p.buf.set_style(shadow, t.base());
    if a.bottom() + 3 <= p.buf.area.bottom() {
        let hint_row = Rect::new(a.x, a.bottom(), a.width, 1);
        p.clear(hint_row);
        p.line(hint_row, 0, hint, t.role_fg(Role::Iris));
    }
    match item {
        _ if chooser_open => chooser(p, r, d, st.layout.view.preset),
        Item::Action(_) => pane(p, r, d),
        _ => presets(p, r, d, &name, st),
    }
    true
}
fn pane(p: &mut Paint, r: Rect, d: &Dialog) {
    let t = p.theme;
    panel(p, r, &d.title, "", Role::Muted);
    let area = Rect::new(r.x + 1, r.y + 1, r.width - 2, r.height - 2);
    let mut lines = Vec::new();
    let mut active = 0;
    for (i, (label, item)) in d.rows.iter().enumerate() {
        let Item::Action(id) = item else { continue };
        let (group, key) = match *id {
            "pane.copy.clean" => (p.tr("TEXT", "ТЕКСТ"), "Ctrl+Shift+C"),
            "paste" => ("", "Ctrl+Shift+V"),
            "selection.pocket" => ("", "B"),
            "pane.find" => ("", "F7"),
            "stage.pane.zoom" => (p.tr("PLACEMENT", "РАЗМЕЩЕНИЕ"), "Z"),
            "stage.pane.side" => ("", "Alt+Enter"),
            "stage.pane.place" => ("", "▸"),
            "rename" => ("", "F2"),
            "pane.clear" => (p.tr("TERMINAL", "ТЕРМИНАЛ"), "Ctrl+L"),
            "agents.interrupt" => (p.tr("CONTROL", "УПРАВЛЕНИЕ"), "Ctrl+C"),
            "agents.stop" => ("", "F8"),
            "pane.copy.screen" => (p.tr("MORE", "ЕЩЁ"), ""),
            _ => ("", ""),
        };
        let danger = matches!(*id, "agents.stop" | "agents.interrupt");
        if !group.is_empty() {
            if i > 0 {
                lines.push(("─", "", false, false, false));
            }
            lines.push((group, "", false, danger, true));
        }
        let (label, key) = label.split_once("  ").unwrap_or((label, key));
        if i == d.index {
            active = lines.len();
        }
        lines.push((label, key, i == d.index, danger, false));
    }
    let n = area.height as usize - 1;
    for (y, (text, key, sel, danger, header)) in lines
        .into_iter()
        .skip((active + 1).saturating_sub(n))
        .take(n)
        .enumerate()
    {
        let a = Rect::new(area.x, area.y + y as u16, area.width, 1);
        if text == "─" {
            p.line(a, 0, p.glyph("-", "─").repeat(a.width as usize), t.dim());
            continue;
        }
        let mut style = if danger {
            t.role_fg(Role::Love)
        } else if header {
            t.dim()
        } else {
            t.text()
        };
        if sel {
            p.buf.set_style(a, t.row_selection());
            p.line(a, 0, p.glyph(">", "▌"), p.style(Role::Iris));
        }
        if sel || header {
            style = style.add_modifier(Modifier::BOLD);
        }
        let w = key.chars().count() as u16 + 1;
        let x = if header { 1 } else { 2 };
        p.line(Rect::new(a.x + x, a.y, a.width - x - w, 1), 0, text, style);
        p.line(Rect::new(a.right() - w, a.y, w, 1), 0, key, t.dim());
    }
    p.line(
        area,
        n,
        p.tr(
            " ↑↓ — item · Enter — run · Esc",
            " ↑↓ — пункт · Enter — выполнить · Esc",
        ),
        t.dim(),
    );
}
fn chooser(p: &mut Paint, r: Rect, d: &Dialog, current: Preset) {
    let t = p.theme;
    panel(
        p,
        r,
        p.tr("View", "Вид"),
        p.tr("Ctrl+B V", "Ctrl+B В"),
        Role::Muted,
    );
    let compact = r.height < 21;
    let h = if compact { 3 } else { 5 };
    let step = if compact { 5 } else { 8 };
    for (i, (_, item)) in d.rows.iter().enumerate().take(5) {
        let Item::Layout(preset) = item else { continue };
        let sel = d.index == i;
        let (title, kind) = match preset {
            Preset::Focus => (p.tr("Focus", "Фокус"), 1),
            Preset::Pair(Some(Axis::Down)) => (p.tr("Stack", "Стопкой"), 3),
            Preset::Pair(_) => (p.tr("Side by side", "Рядом"), 2),
            Preset::Main(_) => (p.tr("Main", "Главный"), 4),
            Preset::Grid(_) => (p.tr("Grid 2×2", "Сетка 2×2"), 5),
            _ => continue,
        };
        let x = r.x + 3 + (i as u16 % 3) * 15;
        let y = r.y + if compact { 1 } else { 2 } + i as u16 / 3 * step;
        let a = Rect::new(x, y, 12, h);
        let style = if sel {
            t.role_fg(Role::Iris)
        } else {
            t.key_desc()
        };
        Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::default(),
                right_title: None,
                bottom_right: None,
                border_style: style,
                bg: t.surface_band(),
                rounded: false,
                focused: sel,
                inset_x: 0,
            },
            t,
            p.buf,
        );
        for dy in 1..h - 1 {
            let row = Rect::new(x + 1, y + dy, 10, 1);
            let mid = dy == 2;
            let w = match kind {
                1 => 10,
                2 => 5,
                3 if dy == 1 => 10,
                4 => 6,
                5 if dy == 1 => 5,
                _ => 0,
            };
            if w > 0 {
                p.buf.set_style(Rect { width: w, ..row }, t.row_selection());
            }
            if mid && matches!(kind, 3 | 5) {
                p.line(
                    row,
                    0,
                    if kind == 3 {
                        "──────────"
                    } else {
                        "─────┼────"
                    },
                    style,
                );
            } else if matches!(kind, 2 | 4 | 5) {
                let n = if kind == 4 { 6 } else { 5 };
                p.line(
                    Rect::new(x + 1 + n, y + dy, 10 - n, 1),
                    0,
                    if mid { "│───" } else { "│" },
                    style,
                );
            }
        }
        let label = Rect::new(x, y + h, 13, 1);
        p.line(
            label,
            0,
            format!("{} ", i + 1),
            if sel {
                style.add_modifier(Modifier::REVERSED)
            } else {
                t.dim()
            },
        );
        p.line(
            Rect::new(x + 2, y + h, 11, 1),
            0,
            title,
            if sel {
                t.role_fg_bold(Role::Text)
            } else {
                t.key_desc()
            },
        );
        if *preset == current {
            p.line(
                Rect::new(x + 3 + (title.chars().count() as u16).min(9), y + h, 1, 1),
                0,
                "●",
                t.role_fg(Role::Success),
            );
        }
    }
    let legend = Rect::new(r.x + 32, r.y + if compact { 6 } else { 12 }, 12, 2);
    p.line(
        legend,
        0,
        p.tr("● current", "● сейчас"),
        t.role_fg(Role::Success),
    );
    p.line(
        legend,
        1,
        p.tr("▮ selected", "▮ выбрано"),
        t.role_fg(Role::Iris),
    );
    let f = Rect::new(r.x + 2, r.bottom() - 5, r.width - 4, 4);
    let (selected_label, selected) = &d.rows[d.index];
    let equalize = matches!(selected, Item::Action("stage.equalize"));
    if !equalize && (matches!(selected, Item::Action(_)) || d.index >= 5) {
        p.line(f, 2, selected_label, t.role_fg_bold(Role::Iris));
    }
    p.line(f, 0, "─".repeat(f.width as usize), t.dim());
    p.line(
        f,
        1,
        p.tr(
            " Equalize panes              Ctrl+B =",
            " Выровнять окна поровну     Ctrl+B =",
        ),
        if equalize {
            t.role_fg_bold(Role::Iris)
        } else {
            t.text()
        },
    );
    p.line(
        f,
        3,
        p.tr(
            "←→↑↓ / 1–5 — view · Enter — apply · Esc",
            "←→↑↓ / 1–5 — вид · Enter — применить · Esc",
        ),
        t.dim(),
    );
}

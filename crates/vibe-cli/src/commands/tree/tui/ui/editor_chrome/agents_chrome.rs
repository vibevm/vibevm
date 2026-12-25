#![deny(unsafe_code)]
use super::{
    glyphs::{ChromeGlyphs, ascii_chrome},
    keybar,
};
use crate::commands::tree::tui::theme::{Role, Theme, Tier};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

pub struct AgentsRibbonGroup {
    pub label: String,
    pub row1: Vec<String>,
    pub row2: Vec<String>,
    pub width: u16,
}
pub struct AgentsRibbonTab {
    pub key: char,
    pub label: String,
}
pub struct AgentsRibbonSpec {
    pub tabs: Vec<AgentsRibbonTab>,
    pub active_tab: usize,
    pub expanded: bool,
    pub right_context: String,
    pub groups: Vec<AgentsRibbonGroup>,
    pub all_commands_label: String,
}
pub struct StatusSegmentStyled {
    pub text: String,
    pub role: Option<Role>,
    pub bold: bool,
}
pub struct ModeToggle {
    pub left: String,
    pub right: String,
    pub right_active: bool,
}

pub fn agents_ribbon_height(area_w: u16, area_h: u16, expanded: bool) -> u16 {
    if area_w < 72 || area_h < 22 {
        0
    } else if expanded {
        4
    } else {
        1
    }
}
fn display(text: &str, ascii: bool) -> String {
    if ascii {
        ascii_chrome(text)
            .replace(['⋯', '…'], "...")
            .replace('×', "x")
    } else {
        text.to_owned()
    }
}
fn fill(area: Rect, style: Style, buf: &mut Buffer) {
    for p in area.positions() {
        buf[p].reset();
        buf[p].set_style(style);
    }
}
fn row(area: Rect, buf: &Buffer) -> Rect {
    Rect {
        height: area.height.min(1),
        ..area
    }
    .intersection(buf.area)
}
fn split_line(a: Rect, left: Line<'_>, right: Line<'_>, buf: &mut Buffer) {
    if a.is_empty() {
        return;
    }
    let w = right.width().min(a.width as usize) as u16;
    buf.set_line(
        a.x,
        a.y,
        &left,
        (a.width - w).saturating_sub(u16::from(w > 0)),
    );
    if w > 0 {
        buf.set_line(a.right() - w, a.y, &right, w);
    }
}

pub fn draw_pause_banner(
    area: Rect,
    reason: &str,
    resume_key: &str,
    lang: crate::commands::tg_i18n::UiLang,
    theme: &Theme,
    buf: &mut Buffer,
) {
    let a = row(area, buf);
    if a.is_empty() {
        return;
    }
    let ascii = theme.tier() == Tier::T0;
    let badge = theme.section_badge(Role::Warning);
    let gold = theme.role_fg_bold(Role::Warning);
    fill(a, theme.section_tint(Role::Warning), buf);
    let mut left = vec![
        Span::raw(" "),
        Span::styled(if ascii { " || " } else { " ‖ " }, badge),
        Span::styled(
            format!(
                " {} ",
                lang.tr("Automations paused", "Автоматизации на паузе")
            ),
            gold,
        ),
    ];
    let parts: Vec<_> = reason.split(" · ").collect();
    for (i, s) in parts.iter().enumerate() {
        if i > 0 {
            left.push(Span::styled(display(" · ", ascii), theme.key_desc()));
        }
        let style = if (i == 0 && parts.len() < 3) || (i == 1 && parts.len() == 3) {
            theme.role_fg_bold(Role::Text)
        } else {
            theme.key_desc()
        };
        left.push(Span::styled(display(s, ascii), style));
    }
    let resume = lang.tr("resume", "возобновить");
    let action = if ascii {
        format!("[{resume_key} - {resume}...]")
    } else {
        format!(" {resume_key} — {resume}… ")
    };
    let mut right = vec![Span::styled(action, badge)];
    if a.width >= 80 {
        right.push(Span::styled(lang.tr(" A ", " Ф "), gold));
        right.push(Span::styled(
            display(lang.tr("— details", "— подробнее"), ascii),
            theme.key_desc(),
        ));
    }
    split_line(a, Line::from(left), Line::from(right), buf);
}
/// Pass the ribbon strip, after planning height against the full viewport.
pub fn draw_agents_ribbon(area: Rect, spec: &AgentsRibbonSpec, theme: &Theme, buf: &mut Buffer) {
    let a = area.intersection(buf.area);
    if a.is_empty() || a.width < 72 {
        return;
    }
    let expanded = spec.expanded && a.height >= 4;
    let ascii = theme.tier() == Tier::T0;
    let band = theme.surface_band();
    fill(
        Rect {
            height: if expanded { 4 } else { 1 },
            ..a
        },
        band,
        buf,
    );
    let badge = theme.section_badge(Role::Muted);
    let mut spans = vec![
        Span::styled("F9", badge),
        Span::styled(if ascii { " | " } else { " │ " }, theme.dim()),
    ];
    for (i, tab) in spec.tabs.iter().enumerate() {
        let active = i == spec.active_tab;
        let style = if active {
            theme.surface_raised().add_modifier(Modifier::BOLD)
        } else {
            theme.role_fg(Role::Subtext)
        };
        if ascii && active {
            spans.push(Span::raw("["));
        }
        spans.push(Span::styled(tab.key.to_string(), badge));
        spans.push(Span::styled(
            format!(" {} ", display(&tab.label, ascii)),
            style,
        ));
        if ascii && active {
            spans.push(Span::raw("]"));
        }
        spans.push(Span::raw("  "));
    }
    let label = spec
        .all_commands_label
        .trim_start_matches(['⋯', '.', '…', ' ']);
    if !label.is_empty() {
        spans.push(Span::styled(
            format!("{} {}", if ascii { "..." } else { "⋯" }, label),
            theme.role_fg(Role::Subtext),
        ));
    }
    let context = display(&spec.right_context, ascii);
    let right = if context.is_empty() {
        Line::default()
    } else {
        Line::raw(format!("{context}  "))
    };
    split_line(a, spans.into(), right, buf);
    if !expanded {
        return;
    }
    let mut x = a.x + 1;
    for (i, g) in spec.groups.iter().enumerate() {
        if x >= a.right() {
            break;
        }
        if i > 0 {
            for y in a.y + 1..a.y + 4 {
                buf.set_string(x, y, if ascii { "|" } else { "│" }, theme.border());
            }
            x += 1;
        }
        let w = g.width.min(a.right() - x);
        if w == 0 {
            continue;
        }
        for (dy, commands) in [(1, &g.row1), (2, &g.row2)] {
            let text = display(&commands.join("  "), ascii);
            buf.set_stringn(x + 1, a.y + dy, text, usize::from(w - 1), theme.text());
        }
        let label = display(&g.label, ascii);
        let pad = (usize::from(w).saturating_sub(label.width()) / 2) as u16;
        buf.set_stringn(
            x + pad,
            a.y + 3,
            label,
            usize::from(w - pad),
            theme.role_fg(Role::Subtext),
        );
        x += w;
    }
}

/// Pass the single status row, immediately above the keybar.
pub fn draw_agents_status(
    area: Rect,
    segments: &[StatusSegmentStyled],
    toggle: Option<&ModeToggle>,
    theme: &Theme,
    buf: &mut Buffer,
) {
    let a = row(area, buf);
    fill(a, theme.base(), buf);
    let ascii = theme.tier() == Tier::T0;
    let mut spans = Vec::new();
    for (i, s) in segments.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(
                format!(" {} ", ChromeGlyphs::hint_separator(ascii)),
                theme.dim(),
            ));
        }
        let mut style = theme.role_fg(s.role.unwrap_or(Role::Text));
        if s.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        spans.push(Span::styled(display(&s.text, ascii), style));
    }
    let pill = |s: &str, active: bool| {
        let text = display(s, ascii);
        if active {
            Span::styled(
                if ascii { format!("[{text}]") } else { text },
                theme.surface_raised().add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(text, theme.role_fg(Role::Subtext))
        }
    };
    let right = toggle
        .map(|m| {
            Line::from(vec![
                pill(&m.left, !m.right_active),
                Span::styled(" | ", theme.dim()),
                pill(&m.right, m.right_active),
            ])
        })
        .unwrap_or_default();
    split_line(a, spans.into(), right, buf);
}
pub fn draw_agents_fkeys(area: Rect, slots: &[(&str, &str)], theme: &Theme, buf: &mut Buffer) {
    let slots: Vec<_> = slots
        .iter()
        .map(|&(key, label)| (key.to_owned(), label, label))
        .collect();
    keybar::draw_slots(area, &slots, theme, buf);
}
pub fn draw_section_header(
    area: Rect,
    title: &str,
    count: usize,
    role: Role,
    open: bool,
    theme: &Theme,
    buf: &mut Buffer,
) {
    let mut a = row(area, buf);
    fill(a, theme.section_tint(role), buf);
    if a.width <= 2 {
        return;
    }
    a.x += 1;
    a.width -= 2;
    let ascii = theme.tier() == Tier::T0;
    let arrow = match (ascii, open) {
        (true, true) => "-",
        (true, false) => "+",
        (false, true) => "▾",
        _ => "▸",
    };
    let badge = if ascii {
        format!("[{count}]")
    } else {
        format!(" {count} ")
    };
    split_line(
        a,
        Line::styled(
            format!("{arrow} {}", title.to_uppercase()),
            theme.role_fg_bold(role),
        ),
        Line::styled(badge, theme.section_badge(role)),
        buf,
    );
}
pub fn draw_card_frame(
    area: Rect,
    stripe_role: Role,
    selected: bool,
    theme: &Theme,
    buf: &mut Buffer,
) {
    let a = area.intersection(buf.area);
    fill(
        a,
        if selected {
            theme.surface_raised()
        } else {
            theme.panel()
        },
        buf,
    );
    if a.width > 1 {
        for y in a.y..a.bottom() {
            buf.set_string(
                a.x + 1,
                y,
                if theme.tier() == Tier::T0 { "|" } else { "▌" },
                theme.role_fg(stripe_role),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    #[test]
    fn ribbon_sizes_and_ascii() {
        assert_eq!(agents_ribbon_height(64, 24, true), 0);
        assert_eq!(agents_ribbon_height(120, 21, true), 0);
        assert_eq!(agents_ribbon_height(120, 36, false), 1);
        assert_eq!(agents_ribbon_height(120, 36, true), 4);
        let spec = AgentsRibbonSpec {
            tabs: vec![AgentsRibbonTab {
                key: 'A',
                label: "Agent".into(),
            }],
            active_tab: 0,
            expanded: true,
            right_context: "Grid ▾".into(),
            groups: vec![AgentsRibbonGroup {
                label: "Run".into(),
                width: 20,
                row1: vec!["Start".into()],
                row2: vec![],
            }],
            all_commands_label: "All commands".into(),
        };
        for (w, h) in [(64, 24), (120, 36)] {
            let t = Theme::new(PaletteName::RosePine, Tier::T0);
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            draw_agents_ribbon(b.area, &spec, &t, &mut b);
            draw_section_header(
                Rect::new(0, 5, w, 1),
                "Ready",
                2,
                Role::Success,
                true,
                &t,
                &mut b,
            );
            draw_card_frame(Rect::new(0, 6, w, 2), Role::Danger, true, &t, &mut b);
            draw_agents_status(Rect::new(0, h - 2, w, 1), &[], None, &t, &mut b);
            draw_agents_fkeys(
                Rect::new(0, h - 1, w, 1),
                &[("F1", "Search"), ("F10", "Exit")],
                &t,
                &mut b,
            );
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.is_ascii() && text.contains("- READY") && text.contains("[2]"));
            assert_eq!(text.contains("F9 | [A Agent ]"), w >= 72);
        }
    }
}

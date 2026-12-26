#![deny(unsafe_code)]
//! Decorate a window snapshot before composition, preserving its content.
use super::slim_bar::{label, width};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{WindowFrame, WindowHits},
};

pub struct Chrome<'a> {
    pub active: bool,
    pub icon: &'a str,
    pub title: &'a str,
    pub path: &'a str,
    pub floating: bool,
    pub fixed: bool,
}
impl Chrome<'_> {
    pub fn render(&self, tier: UiTier, lang: UiLang, area: Rect, b: &mut Buffer) -> WindowHits {
        self.render_with_badge(tier, lang, area, b, None)
    }
    pub fn render_with_badge(
        &self,
        tier: UiTier,
        lang: UiLang,
        area: Rect,
        b: &mut Buffer,
        badge: Option<(&str, ratatui_core::style::Color)>,
    ) -> WindowHits {
        use vibe_tui_kit::theme::palette::*;
        let a = area.intersection(b.area);
        let mut hits = WindowFrame {
            tier,
            active: self.active,
            title: "",
            lock_badge: None,
        }
        .render_with_hits(a, b);
        if a.width < 2 || a.height < 2 {
            return hits;
        }
        let t = UiTokens::for_tier(tier);
        if hits.content.width > 0 {
            hits.content.x += 1;
            hits.content.width -= 1;
        }
        if tier == UiTier::T3 {
            for y in a.y..a.bottom() {
                for x in a.x..a.right() {
                    let c = &mut b[(x, y)];
                    if y == a.y || y == a.bottom() - 1 || x == a.x || x == a.right() - 1 {
                        c.modifier.remove(Modifier::BOLD);
                        if c.symbol() == " " {
                            c.fg = TXT;
                        }
                    }
                    c.bg = PANEL;
                }
            }
        }
        if a.width <= 9 {
            return hits;
        }
        let start = a.x + 8;
        let mut end = a.right() - 1;
        let mut row = |x, w, text: &str, s| label(b, tier, Rect::new(x, a.y, w, 1), text, s);
        let mut badges = Vec::new();
        if self.floating {
            badges.push(lang.tr("◱ floating", "◱ плавает"));
        }
        if self.fixed {
            badges.push(if tier == UiTier::T3 { "🔒" } else { "[!]" });
            badges.push(lang.tr("Fixed size", "Фиксированный размер"));
        }
        if let Some((text, _)) = badge {
            badges.push(text);
        }
        if !badges.is_empty() {
            let mut text = format!(" {} ", badges.join(" "));
            if self.fixed && width(&text).saturating_add(4) > end - start {
                text = " [!] ".into();
            }
            let n = width(&text).min((end - start).saturating_sub(4));
            end -= n;
            let style = if tier == UiTier::T3 {
                t.launcher.fg(badge.map_or(DIM, |(_, color)| color))
            } else {
                t.launcher
            };
            row(end, n, &text, style.add_modifier(Modifier::BOLD));
        }
        let title = format!("{} {} ", self.icon, self.title);
        let n = width(&title).min(end - start);
        row(
            start,
            n,
            &title,
            if self.active {
                t.window_active.add_modifier(Modifier::BOLD)
            } else {
                t.settings_inspector
            },
        );
        let path = format!("{} ", self.path);
        row(
            start + n,
            width(&path).min(end - start - n),
            &path,
            if self.active {
                t.settings_inspector
            } else {
                t.window_inactive
            },
        );
        hits
    }
}

pub(crate) fn exit_footer(b: &mut Buffer, tier: UiTier, lang: UiLang, code: i32) {
    use ratatui_core::style::Style;
    use vibe_tui_kit::theme::palette::*;
    let r = b.area;
    let text = format!(
        " {} {code} · {}",
        lang.tr("Exit code", "Код выхода"),
        lang.tr(
            "R — restart · Enter — dismiss",
            "R — перезапустить · Enter — убрать"
        )
    );
    let style = if tier == UiTier::T3 {
        Style::default()
            .bg(CARD2)
            .fg(if code == 0 { GREEN } else { RED })
    } else {
        Style::default().add_modifier(Modifier::REVERSED)
    };
    let row = Rect::new(r.x + 1, r.bottom() - 2, r.width - 2, 1);
    for x in row.x..row.right() {
        b[(x, row.y)].reset();
    }
    b.set_style(row, style);
    label(b, tier, row, &text, style);
}

pub(crate) fn moving(b: &mut Buffer, d: crate::shell::host::Display, r: vibe_mux::wm::Rect) {
    use vibe_tui_kit::theme::palette::*;
    let a = Rect::new(r.x, r.y, r.width, r.height).intersection(b.area);
    if a.is_empty() {
        return;
    }
    let mut s = UiTokens::for_tier(d.tier)
        .key_tip
        .add_modifier(Modifier::BOLD);
    if d.tier == UiTier::T3 {
        s = s.fg(ACC).bg(SEL);
    }
    for y in a.y..a.bottom() {
        for x in a.x..a.right() {
            if x == a.x || x + 1 == a.right() || y == a.y || y + 1 == a.bottom() {
                b[(x, y)].set_style(s);
            }
        }
    }
    let bar = Rect::new(0, d.height - 1, d.width, 1);
    for x in 0..d.width {
        b[(x, bar.y)].reset();
        b[(x, bar.y)].set_style(s);
    }
    label(
        b,
        d.tier,
        bar,
        d.lang.tr(
            " Arrows — move · Shift+arrows — resize · Enter — confirm · Esc — cancel",
            " Стрелки — двигать · Shift+стрелки — размер · Enter — готово · Esc — отмена",
        ),
        s,
    );
}

pub(crate) fn program(title: &str) -> &str {
    let lower = title.to_ascii_lowercase();
    if lower.contains("note") || lower.ends_with(".md") {
        "✎"
    } else if ["vim", "editor", "emacs", "nano"]
        .iter()
        .any(|k| lower.contains(k))
    {
        "◆"
    } else if lower.contains("tail") || lower.contains("log") {
        "≡"
    } else if lower.contains("test") || lower.contains("run") || lower.contains("cargo") {
        "▸"
    } else {
        "$"
    }
}
#[test]
fn failed_program_badge() {
    use vibe_tui_kit::theme::palette::RED;
    let a = Rect::new(0, 0, 48, 8);
    let mut b = Buffer::empty(a);
    let title = "cargo test";
    Chrome {
        active: true,
        icon: program(title),
        title,
        path: "",
        floating: false,
        fixed: false,
    }
    .render_with_badge(UiTier::T3, UiLang::Ru, a, &mut b, Some(("× 1", RED)));
    assert_eq!(b[(8, 0)].symbol(), "▸");
    assert!(b.content.iter().any(|c| c.symbol() == "×" && c.fg == RED));
}

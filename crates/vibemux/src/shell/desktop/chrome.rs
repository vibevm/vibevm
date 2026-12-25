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
        let style = if self.active {
            t.window_active.add_modifier(Modifier::BOLD)
        } else {
            t.window_inactive
        };
        let right = a.right() - 1;
        let bottom = a.bottom() - 1;
        let mut row = |x, w, text: &str, s| label(b, tier, Rect::new(x, a.y, w, 1), text, s);
        // WindowFrame starts at +1. Move controls and their hit boxes together.
        for hit in [&mut hits.close, &mut hits.minimize, &mut hits.menu_or_zoom] {
            if hit.is_empty() || hit.x + 1 >= right {
                *hit = Rect::default();
            } else {
                hit.x += 1;
            }
        }
        let line = if self.active { "━" } else { "─" };
        let rail = if tier == UiTier::T0 {
            line.repeat((a.width - 2) as usize)
        } else {
            String::new()
        };
        row(a.x + 1, a.width - 2, &rail, style);
        let glyphs = vibe_tui_kit::Glyphs::for_tier(tier);
        for (hit, glyph, color) in [
            (hits.close, glyphs.close, t.close),
            (hits.minimize, glyphs.minimize, t.minimize),
            (hits.menu_or_zoom, glyphs.maximize, t.maximize),
        ] {
            if !hit.is_empty() {
                row(hit.x, 1, &glyph.to_string(), color);
            }
        }
        if a.width > 9 {
            let start = a.x + 8;
            let mut badges = Vec::new();
            if self.floating {
                badges.push(lang.tr("floating", "плавает"));
            }
            if self.fixed {
                badges.push(lang.tr("Fixed size", "Фиксированный размер"));
            }
            let mut badge = badges.join(" · ");
            if self.fixed {
                badge.insert_str(0, if tier == UiTier::T3 { "🔒 " } else { "[!] " });
            }
            if width(&badge) + 5 > right - start && self.fixed {
                badge = "[!]".into();
            }
            let size = width(&badge).min((right - start).saturating_sub(4));
            let end = right - size;
            row(end, size, &badge, t.settings_inspector);
            let title = format!("{} {}", self.icon, self.title);
            let n = width(&title).min(end - start);
            row(
                start,
                n,
                &title,
                if self.active { style } else { t.launcher },
            );
            if start + n < end {
                row(
                    start + n,
                    end - start - n,
                    &format!("  {}", self.path),
                    t.settings_inspector.add_modifier(Modifier::DIM),
                );
            }
        }
        if tier == UiTier::T0 {
            // Focus must survive monochrome output, independent of title length.
            let [tl, tr, bl, br, v] = if self.active {
                ["┏", "┓", "┗", "┛", "┃"]
            } else {
                ["┌", "┐", "└", "┘", "│"]
            };
            for (x, y, text) in [
                (a.x, a.y, tl),
                (right, a.y, tr),
                (a.x, bottom, bl),
                (right, bottom, br),
            ] {
                label(b, tier, Rect::new(x, y, 1, 1), text, style);
            }
            for y in a.y + 1..bottom {
                for x in [a.x, right] {
                    label(b, tier, Rect::new(x, y, 1, 1), v, style);
                }
            }
            label(
                b,
                tier,
                Rect::new(a.x + 1, bottom, a.width - 2, 1),
                &line.repeat((a.width - 2) as usize),
                style,
            );
        }
        hits
    }
}

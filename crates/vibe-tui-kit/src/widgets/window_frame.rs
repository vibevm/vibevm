use super::*;

#[derive(Clone, Copy, Debug)]
pub struct WindowFrame<'a> {
    pub tier: UiTier,
    pub active: bool,
    pub title: &'a str,
    pub lock_badge: Option<&'a str>,
}

/// Empty rectangles denote controls that did not fit.
#[derive(Default, Debug)]
pub struct WindowHits {
    pub content: Rect,
    pub close: Rect,
    pub minimize: Rect,
    pub menu_or_zoom: Rect,
    pub shadow_offset: Option<(u16, u16)>,
}

impl WindowFrame<'_> {
    /// Paint only the chrome; the compositor owns the content and shadow.
    pub fn render_with_hits(&self, area: Rect, b: &mut Buffer) -> WindowHits {
        let a = area.intersection(b.area);
        if a.width < 2 || a.height < 2 {
            return WindowHits::default();
        }
        let t = UiTokens::for_tier(self.tier);
        let g = Glyphs::for_tier(self.tier);
        let s = if self.active {
            t.window_active.add_modifier(Modifier::BOLD)
        } else {
            t.window_inactive.remove_modifier(Modifier::BOLD)
        };
        let content = border(b, a, self.tier, s);
        if self.tier == UiTier::T0 {
            let [tl, tr, bl, br, h, v] = if self.active {
                ["┏", "┓", "┗", "┛", "━", "┃"]
            } else {
                ["┌", "┐", "└", "┘", "─", "│"]
            };
            let (right, bottom) = (a.right() - 1, a.bottom() - 1);
            for x in a.x + 1..right {
                b[(x, a.y)].set_symbol(h);
                b[(x, bottom)].set_symbol(h);
            }
            for y in a.y + 1..bottom {
                b[(a.x, y)].set_symbol(v);
                b[(right, y)].set_symbol(v);
            }
            b[(a.x, a.y)].set_symbol(tl);
            b[(right, a.y)].set_symbol(tr);
            b[(a.x, bottom)].set_symbol(bl);
            b[(right, bottom)].set_symbol(br);
        }
        let mut line = Rect::new(a.x + 1, a.y, a.width - 2, 1);
        let pad_style = if self.tier == UiTier::T3 {
            Style::default().bg(crate::theme::palette::PANEL)
        } else {
            Style::default()
        };
        let muted = if self.tier == UiTier::T3 {
            Style::default()
                .fg(crate::theme::palette::FAINT)
                .bg(crate::theme::palette::PANEL)
        } else {
            Style::default()
        };
        let mut button = |ch: char, active_style: Style| {
            let gap = take(&mut line, 1);
            label(b, gap, " ", pad_style);
            let hit = take(&mut line, 1);
            let st = if self.active { active_style } else { muted };
            label(b, hit, &ch.to_string(), st);
            hit
        };
        let hits = WindowHits {
            content,
            close: button(g.close, t.close),
            minimize: button(g.minimize, t.minimize),
            menu_or_zoom: button(g.maximize, t.maximize),
            shadow_offset: (self.tier == UiTier::T3).then_some((1, 1)),
        };
        let gap = take(&mut line, 1);
        label(b, gap, " ", pad_style);
        if let Some(lock) = self.lock_badge {
            let lock_w = width(lock).saturating_add(2);
            if line.width > lock_w {
                let keep = line.width - lock_w;
                let badge_rect = Rect::new(line.x + keep, line.y, lock_w, 1);
                label(b, badge_rect, &format!(" {lock} "), s);
                line.width = keep;
            }
        }
        if !self.title.is_empty() && line.width > 0 {
            let title_str = format!("{} ", self.title);
            let tw = width(&title_str).min(line.width);
            let title_rect = Rect::new(line.x, line.y, tw, 1);
            label(b, title_rect, &title_str, s);
        }
        hits
    }
}
impl Widget for WindowFrame<'_> {
    fn render(self, a: Rect, b: &mut Buffer) {
        self.render_with_hits(a, b);
    }
}

#[test]
fn monochrome_focus() {
    let area = Rect::new(0, 0, 20, 4);
    let mut b = Buffer::empty(area);
    for (active, corner) in [(true, "┏"), (false, "┌")] {
        WindowFrame {
            tier: UiTier::T0,
            active,
            title: "test",
            lock_badge: None,
        }
        .render_with_hits(area, &mut b);
        assert_eq!(b[(0, 0)].symbol(), corner);
        assert_eq!(b[(8, 0)].symbol(), "t");
        assert_eq!(b[(8, 0)].modifier.contains(Modifier::BOLD), active);
        assert_eq!(b[(15, 0)].symbol(), if active { "━" } else { "─" });
    }
}

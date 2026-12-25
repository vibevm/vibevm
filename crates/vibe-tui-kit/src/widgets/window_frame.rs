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
        let mut button = |ch: char, style: Style| {
            let hit = take(&mut line, 1);
            label(b, hit, &ch.to_string(), style);
            take(&mut line, 1);
            hit
        };
        let hits = WindowHits {
            content,
            close: button(g.close, t.close),
            minimize: button(g.minimize, t.minimize),
            menu_or_zoom: button(
                g.maximize,
                if self.tier == UiTier::T3 {
                    t.maximize.fg(Color::Rgb(105, 210, 149))
                } else {
                    t.maximize
                },
            ),
            shadow_offset: (self.tier == UiTier::T3).then_some((1, 1)),
        };
        if let Some(lock) = self.lock_badge {
            let space = line.width.saturating_sub(width(lock));
            let title = take(&mut line, space);
            label(b, line, lock, s);
            line = title;
        }
        label(b, line, self.title, s);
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
        assert_eq!(b[(7, 0)].symbol(), "t");
        assert_eq!(b[(7, 0)].modifier.contains(Modifier::BOLD), active);
    }
}

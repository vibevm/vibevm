use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Scrim {
    pub tier: UiTier,
}
impl Widget for Scrim {
    fn render(self, area: Rect, b: &mut Buffer) {
        let a = area.intersection(b.area);
        match self.tier {
            UiTier::T3 => {
                b.set_style(a, Style::default().add_modifier(Modifier::DIM));
            }
            UiTier::T0 => {
                for y in a.y..a.bottom() {
                    for x in a.x..a.right() {
                        b[(x, y)].set_style(Style::reset());
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModalFrame<'a> {
    pub tier: UiTier,
    pub title: &'a str,
}
impl ModalFrame<'_> {
    pub fn render_inner(self, area: Rect, b: &mut Buffer) -> Rect {
        let a = area.intersection(b.area);
        let t = UiTokens::for_tier(self.tier);
        fill(b, a, t.overlay);
        let inner = border(b, a, self.tier, t.window_active);
        if inner.width > 0 {
            label(
                b,
                Rect::new(inner.x, a.y, inner.width, 1),
                self.title,
                t.overlay.add_modifier(Modifier::BOLD),
            );
        }
        inner
    }
}
impl Widget for ModalFrame<'_> {
    fn render(self, a: Rect, b: &mut Buffer) {
        self.render_inner(a, b);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HudToast<'a> {
    pub tier: UiTier,
    pub message: &'a str,
}
impl Widget for HudToast<'_> {
    fn render(self, area: Rect, b: &mut Buffer) {
        let w = width(self.message);
        let a = centered(area.intersection(b.area), w.saturating_add(6), 3);
        let s = UiTokens::for_tier(self.tier).hud;
        fill(b, a, s);
        let inner = if a.width >= 3 && a.height == 3 {
            border(b, a, self.tier, s)
        } else {
            a
        };
        label(
            b,
            centered(inner, w, 1),
            self.message,
            s.add_modifier(Modifier::BOLD),
        );
    }
}

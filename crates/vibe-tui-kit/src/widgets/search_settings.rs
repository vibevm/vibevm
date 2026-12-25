use super::*;

fn lines(b: &mut Buffer, a: Rect, text: &str, s: Style) {
    for (i, line) in text.lines().take(a.height as usize).enumerate() {
        label(b, row(a, i as u16), line, s);
    }
}
fn below(a: Rect, n: u16) -> Rect {
    let h = n.min(a.height);
    Rect::new(a.x, a.y + h, a.width, a.height - h)
}

#[derive(Clone, Copy, Debug)]
pub struct SearchGroup<'a> {
    pub title: &'a str,
    pub items: &'a [&'a str],
}
#[derive(Clone, Copy, Debug)]
pub struct SearchPanel<'a> {
    pub tier: UiTier,
    pub scopes: &'a [&'a str],
    pub scope: usize,
    pub query: &'a str,
    pub groups: &'a [SearchGroup<'a>],
    pub selected: Option<(usize, usize)>,
    pub preview: &'a str,
}
impl Widget for SearchPanel<'_> {
    fn render(self, area: Rect, b: &mut Buffer) {
        let a = area.intersection(b.area);
        let t = UiTokens::for_tier(self.tier);
        fill(b, a, t.search);
        let mut tabs = row(a, 0);
        for (i, name) in self.scopes.iter().enumerate() {
            label(
                b,
                take(&mut tabs, width(name)),
                name,
                if i == self.scope {
                    selection(self.tier)
                } else {
                    t.search
                },
            );
            take(&mut tabs, 1);
        }
        let input = row(a, 1);
        fill(b, input, t.overlay);
        label(b, input, &format!("> {}", self.query), t.overlay);
        let mut preview = below(a, 2);
        let list = take(&mut preview, a.width / 2);
        fill(b, preview, t.settings_inspector);
        lines(b, preview, self.preview, t.settings_inspector);
        let mut y = 0;
        for (g, group) in self.groups.iter().enumerate() {
            if y >= list.height {
                return;
            }
            label(
                b,
                row(list, y),
                group.title,
                t.search.add_modifier(Modifier::BOLD),
            );
            y += 1;
            for (i, item) in group.items.iter().enumerate() {
                if y >= list.height {
                    return;
                }
                label(
                    b,
                    row(list, y),
                    item,
                    if self.selected == Some((g, i)) {
                        selection(self.tier)
                    } else {
                        t.search
                    },
                );
                y += 1;
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SettingsPage<'a> {
    pub tier: UiTier,
    pub lang: crate::UiLang,
    pub categories: &'a [&'a str],
    pub category: usize,
    pub options: &'a [(&'a str, &'a str)],
    pub selected: usize,
    pub inspector: &'a str,
    pub origin: &'a str,
}
impl Widget for SettingsPage<'_> {
    fn render(self, area: Rect, b: &mut Buffer) {
        let a = area.intersection(b.area);
        let t = UiTokens::for_tier(self.tier);
        fill(b, a, t.overlay);
        let sep = if self.tier == UiTier::T3 { "▸" } else { ">" };
        let name = self
            .categories
            .get(self.category)
            .copied()
            .unwrap_or_default();
        label(
            b,
            row(a, 0),
            &format!("0 {} {sep} {name}", self.lang.tr("Settings", "Настройки")),
            t.overlay.add_modifier(Modifier::BOLD),
        );
        let mut side = below(a, 1);
        let cats = take(&mut side, a.width / 4);
        let values = take(&mut side, (u32::from(a.width) * 2 / 5) as u16);
        for (i, name) in self
            .categories
            .iter()
            .take(cats.height as usize)
            .enumerate()
        {
            label(
                b,
                row(cats, i as u16),
                name,
                if i == self.category {
                    selection(self.tier)
                } else {
                    t.overlay
                },
            );
        }
        for (i, (key, value)) in self.options.iter().take(values.height as usize).enumerate() {
            let mut line = row(values, i as u16);
            let s = if i == self.selected {
                selection(self.tier)
            } else {
                t.overlay
            };
            label(b, take(&mut line, values.width / 2), key, s);
            label(b, line, value, s);
        }
        fill(b, side, t.settings_inspector);
        if side.height > 0 {
            side.height -= 1;
            lines(b, side, self.inspector, t.settings_inspector);
            label(
                b,
                Rect::new(side.x, side.bottom(), side.width, 1),
                self.origin,
                t.settings_inspector.add_modifier(Modifier::BOLD),
            );
        }
    }
}

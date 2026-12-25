use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonMode {
    AutoHide,
    TabsOnly,
    Expanded,
    Compact,
}
impl RibbonMode {
    /// AutoHide never displaces the desktop, even when revealed.
    pub fn reserved_rows(self) -> u16 {
        match self {
            Self::AutoHide => 0,
            Self::Expanded => 3,
            _ => 1,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct RibbonItem<'a> {
    pub title: &'a str,
    pub icon: &'a str,
    pub key_tip: &'a str,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RibbonTarget {
    Tab(usize),
    Command(usize),
}
#[derive(Clone, Copy, Debug)]
pub struct Ribbon<'a> {
    pub tier: UiTier,
    pub mode: RibbonMode,
    pub revealed: bool,
    pub show_tips: bool,
    pub tabs: &'a [RibbonItem<'a>],
    pub active_tab: usize,
    pub commands: &'a [RibbonItem<'a>],
}
impl Ribbon<'_> {
    pub fn render_with_hits(&self, area: Rect, b: &mut Buffer) -> Vec<(RibbonTarget, Rect)> {
        let mut hits = Vec::new();
        let mut a = area.intersection(b.area);
        let rows = match self.mode {
            RibbonMode::AutoHide if self.revealed => 3,
            mode => mode.reserved_rows(),
        };
        a.height = a.height.min(rows);
        if a.is_empty() {
            return hits;
        }
        let t = UiTokens::for_tier(self.tier);
        fill(b, a, t.ribbon);
        let compact = self.mode == RibbonMode::Compact;
        let mut strip = |mut line: Rect, items: &[RibbonItem<'_>], tabs: bool| {
            for (i, item) in items.iter().enumerate() {
                let tip = if self.show_tips && !item.key_tip.is_empty() {
                    format!("[{}]", item.key_tip)
                } else {
                    String::new()
                };
                let text = if compact { item.icon } else { item.title };
                let n = width(&tip).saturating_add(width(text));
                if n > line.width || line.height == 0 {
                    break;
                }
                let hit = take(&mut line, n);
                let mut rest = hit;
                let badge = take(&mut rest, width(&tip));
                label(b, badge, &tip, t.key_tip.add_modifier(Modifier::BOLD));
                label(
                    b,
                    rest,
                    text,
                    if tabs && i == self.active_tab {
                        selection(self.tier)
                    } else {
                        t.ribbon
                    },
                );
                hits.push((
                    if tabs {
                        RibbonTarget::Tab(i)
                    } else {
                        RibbonTarget::Command(i)
                    },
                    hit,
                ));
                take(&mut line, 1);
            }
        };
        if !compact {
            strip(row(a, 0), self.tabs, true);
        }
        if compact || rows == 3 {
            strip(row(a, if compact { 0 } else { 1 }), self.commands, false);
        }
        if a.height == 3 {
            label(
                b,
                row(a, 2),
                &Glyphs::for_tier(self.tier)
                    .horizontal
                    .to_string()
                    .repeat(a.width as usize),
                t.window_inactive,
            );
        }
        hits
    }
}
impl Widget for Ribbon<'_> {
    fn render(self, a: Rect, b: &mut Buffer) {
        self.render_with_hits(a, b);
    }
}

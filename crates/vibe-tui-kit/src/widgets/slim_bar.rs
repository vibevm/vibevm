use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarWidth {
    Wide,
    Regular,
    Compact,
    Tiny,
}
impl BarWidth {
    pub fn classify(w: u16) -> Self {
        match w {
            110.. => Self::Wide,
            80.. => Self::Regular,
            48.. => Self::Compact,
            _ => Self::Tiny,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct SlimBar<'a> {
    pub tier: UiTier,
    pub session: &'a str,
    pub desktops: &'a [&'a str],
    pub current: usize,
    pub size_owner: &'a str,
    pub locked: bool,
}
impl Widget for SlimBar<'_> {
    fn render(self, area: Rect, b: &mut Buffer) {
        let mut line = row(area.intersection(b.area), 0);
        let mode = BarWidth::classify(line.width);
        let s = UiTokens::for_tier(self.tier).slim_bar;
        fill(b, line, s);
        let lock = if self.locked { "!" } else { "" };
        let hint = match mode {
            BarWidth::Wide | BarWidth::Regular => format!(" {lock}size: {}", self.size_owner),
            BarWidth::Compact => format!(" {lock}{}", self.size_owner),
            BarWidth::Tiny => lock.to_owned(),
        };
        let available = line
            .width
            .saturating_sub(width(&hint).min((line.width / 3).max(1)));
        let mut left = take(&mut line, available);
        label(b, line, &hint, s.add_modifier(Modifier::BOLD));
        let badge = format!("[{}] ", self.session);
        let limit = (left.width / 3).min(width(&badge));
        label(
            b,
            take(&mut left, limit),
            &badge,
            s.add_modifier(Modifier::BOLD),
        );
        let count = self.desktops.len();
        if count == 0 {
            return;
        }
        let slot = match mode {
            BarWidth::Wide => 20,
            BarWidth::Regular => 12,
            BarWidth::Compact => 4,
            BarWidth::Tiny => 1,
        };
        let shown = (left.width as usize / slot).max(1).min(count);
        let start = self.current.saturating_sub(shown / 2).min(count - shown);
        for i in start..start + shown {
            let name = match mode {
                BarWidth::Wide => format!("{}:{}", i + 1, self.desktops[i]),
                BarWidth::Regular => self.desktops[i].to_owned(),
                BarWidth::Compact => (i + 1).to_string(),
                BarWidth::Tiny => ".".to_owned(),
            };
            let n = width(&name).min(slot as u16 - 1).max(1);
            label(
                b,
                take(&mut left, n),
                &name,
                if i == self.current {
                    selection(self.tier)
                } else {
                    s
                },
            );
            if slot > 1 {
                take(&mut left, 1);
            }
        }
    }
}

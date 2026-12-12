specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");

use super::super::theme::{Role, Theme};
use super::{
    active_selection,
    hit_map::{HitMap, HitTarget},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::Span,
    widgets::Widget,
};

pub(crate) struct KeyCap<'a> {
    pub num: &'a str,
    pub label: &'a str,
    pub target: Option<HitTarget>,
    pub enabled: bool,
}

pub(crate) struct KeyBar<'a> {
    pub items: &'a [KeyCap<'a>],
}

impl KeyBar<'_> {
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#window-aesthetics"
    )]
    pub(crate) fn render(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        mut hits: Option<&mut HitMap>,
    ) {
        if area.is_empty() {
            return;
        }
        let base = Style::new()
            .bg(theme.color(Role::Base))
            .fg(theme.color(Role::Text));
        for x in area.x..area.right() {
            buf[(x, area.y)].reset();
            buf[(x, area.y)].set_style(base);
        }
        let count = self.items.len().min(usize::from(area.width / 4)) as u16;
        if count == 0 {
            return;
        }
        let digit = base
            .fg(theme.color(Role::Accent))
            .add_modifier(Modifier::BOLD);
        let disabled = Style::new()
            .fg(theme.color(Role::Muted))
            .bg(theme.color(Role::Surface1));
        let mut x = area.x;
        for (i, key) in self.items[..usize::from(count)].iter().enumerate() {
            let width = area.width / count + u16::from((i as u16) < area.width % count);
            let slot = Rect::new(x, area.y, width, 1);
            let (start, _) = buf.set_stringn(x, area.y, key.num, usize::from(width - 1), digit);
            let label = Rect::new(start, area.y, slot.right() - start, 1);
            buf.set_style(
                label,
                if key.enabled {
                    active_selection(theme)
                } else {
                    disabled
                },
            );
            Span::raw(key.label).render(label, buf);
            if key.enabled
                && let (Some(map), Some(hit)) = (hits.as_deref_mut(), key.target)
            {
                map.push(slot, hit);
            }
            x = slot.right();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keybar_renders_two_tone_pills_hits_and_narrow_collapse() {
        let theme = Theme::default();
        let items = [
            KeyCap {
                num: "1",
                label: "界界",
                target: Some(HitTarget::Pane(1)),
                enabled: true,
            },
            KeyCap {
                num: "10",
                label: "Exit",
                target: Some(HitTarget::Pane(2)),
                enabled: false,
            },
        ];
        let bar = KeyBar { items: &items };
        for width in 0..=40 {
            let area = Rect::new(0, 0, width, 1);
            let mut buf = Buffer::empty(area);
            let mut hits = HitMap::default();
            bar.render(area, &mut buf, &theme, Some(&mut hits));
            if width < 4 {
                assert_eq!(hits.hit(0, 0), None);
                continue;
            }
            let split = if width < 8 { width } else { width.div_ceil(2) };
            assert_eq!(buf[(0, 0)].fg, theme.color(Role::Accent));
            assert_eq!(buf[(0, 0)].bg, theme.color(Role::Base));
            assert_eq!(buf[(1, 0)].symbol(), "界");
            assert_eq!(buf[(1, 0)].bg, theme.color(Role::Accent));
            assert_eq!(hits.hit(0, 0), items[0].target);
            assert_eq!(hits.hit(split - 1, 0), items[0].target);
            assert_eq!(hits.hit(split, 0), None);
            if width >= 8 {
                assert_eq!(buf[(split, 0)].symbol(), "1");
                assert_eq!(buf[(split + 2, 0)].bg, theme.color(Role::Surface1));
                assert_eq!(hits.hit(width - 1, 0), None);
            }
        }
    }
}

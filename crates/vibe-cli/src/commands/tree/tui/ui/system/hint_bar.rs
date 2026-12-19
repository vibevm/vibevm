#![deny(unsafe_code)]
use super::*;
#[derive(Clone, Copy)]
pub(crate) struct HintEntry<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub priority: u8,
    pub is_help: bool,
}
#[derive(Debug)]
pub(crate) struct PlannedHint {
    pub x: u16,
    pub width: u16,
    pub original_index: usize,
    pub text: String,
}
pub(crate) struct HintBar;
impl HintBar {
    /// M6 advertises only available actions. Filter before planning so other
    /// hints can use the space. The caller identifies the live submit key.
    pub fn gate_submit(entries: &mut Vec<HintEntry<'_>>, key: &str, enabled: bool) {
        if !enabled {
            entries.retain(|entry| entry.key != key);
        }
    }

    /// Lower priority numbers go first. Reserve help but display it last.
    pub fn plan(width: u16, entries: &[HintEntry<'_>], tier: Tier) -> Vec<PlannedHint> {
        let mut order: Vec<_> = entries.iter().enumerate().collect();
        order.sort_by_key(|(_, e)| (!e.is_help, e.priority));
        let mut out = Vec::new();
        let mut room = usize::from(width);
        for (i, e) in order {
            let key = display(e.key, tier);
            if key.is_empty() {
                continue;
            }
            let mut text = format!("{key}: {}", display(e.label, tier));
            if e.is_help && text.width() > room {
                text = key.into_owned()
            }
            if text.width() <= room {
                let width = cells(text.width());
                room = room.saturating_sub(text.width() + 3);
                out.push(PlannedHint {
                    x: 0,
                    width,
                    original_index: i,
                    text,
                });
            }
        }
        out.sort_by_key(|h| entries[h.original_index].is_help);
        let mut x = 0u16;
        for h in &mut out {
            h.x = x;
            x = x.saturating_add(h.width).saturating_add(3);
        }
        out
    }
    /// Planned spans are relative; painted spans are absolute.
    pub fn paint(
        area: Rect,
        entries: &[HintEntry<'_>],
        modal: bool,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> Vec<PlannedHint> {
        let mut a = area.intersection(buf.area);
        if a.is_empty() {
            return vec![];
        }
        a.height = 1;
        let s = SystemStyle(theme);
        let ink = s.base().patch(theme.hint_bar(modal));
        fill(a, ink, buf);
        let mut hints = Self::plan(a.width, entries, s.tier());
        let mut run = String::new();
        for h in &mut hints {
            h.x += a.x;
            if !run.is_empty() {
                run.push_str(separator(s.tier()));
            }
            run.push_str(&h.text);
        }
        buf.set_string(a.x, a.y, run, ink);
        hints
    }
}

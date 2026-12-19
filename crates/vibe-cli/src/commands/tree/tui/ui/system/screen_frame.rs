#![deny(unsafe_code)]
use super::*;
#[derive(Debug, Clone, Copy)]
pub(crate) enum StatusKind {
    Success,
    Warning,
    Error,
    Progress,
    Info,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScreenFrameLayout {
    pub context: Rect,
    pub air_row: Option<Rect>,
    pub body: Rect,
    pub hints: Rect,
}
pub(crate) struct ScreenFrame;
impl ScreenFrame {
    /// M5: `area` excludes the two shell rows. At 24 total rows or fewer
    /// reclaim the context spacer for data instead of shrinking the panels.
    pub fn plan(area: Rect) -> ScreenFrameLayout {
        let hints = Rect {
            y: area.bottom().saturating_sub(area.height.min(1)),
            height: area.height.min(1),
            ..area
        };
        let context = Rect {
            height: u16::from(area.height >= 2),
            ..area
        };
        let air_row = (area.height > 22).then(|| Rect {
            y: context.bottom(),
            height: 1,
            ..area
        });
        let y = air_row.unwrap_or(context).bottom();
        ScreenFrameLayout {
            context,
            air_row,
            body: Rect {
                y,
                height: hints.y - y,
                ..area
            },
            hints,
        }
    }
}

pub(crate) fn paint_context_bar(
    area: Rect,
    left_primary: &str,
    left_meta: &str,
    right_status: Option<(&str, StatusKind, &str)>,
    theme: &Theme,
    buf: &mut Buffer,
) {
    let mut a = area.intersection(buf.area);
    if a.is_empty() {
        return;
    }
    a.height = 1;
    let s = SystemStyle(theme);
    let tier = s.tier();
    fill(a, s.base(), buf);
    // Always reserve one glyph and a gutter, even while idle.
    let mut room = usize::from(a.width).saturating_sub(3);
    let primary = wrap::truncate_tail(left_primary, room, tier);
    room -= primary.width();
    let meta = detail(left_meta, room, tier);
    room -= meta.width();
    buf.set_string(a.x, a.y, &primary, s.subtle());
    buf.set_string(a.x + cells(primary.width()), a.y, meta, s.muted());
    let Some((msg, kind, extra)) = right_status else {
        return;
    };
    let (mark, ink) = match kind {
        StatusKind::Info => ("", theme.status_info()),
        StatusKind::Success => (if s.mono() { "+" } else { "✓" }, s.success()),
        StatusKind::Warning => ("!", s.warning()),
        StatusKind::Error => (if s.mono() { "x" } else { "✕" }, s.danger()),
        StatusKind::Progress => (if s.mono() { "*" } else { "…" }, theme.status_info()),
    };
    let mut status = mark.to_owned();
    if room >= 2 && !msg.is_empty() {
        if !mark.is_empty() {
            status.push(' ');
        }
        status.push_str(&wrap::truncate_tail(msg, room - 1, tier));
    }
    let extra = detail(extra, room + 1 - status.width(), tier);
    let x = a.right() - cells(extra.width());
    buf.set_string(x - cells(status.width()), a.y, status, ink);
    if !extra.is_empty() {
        buf.set_string(x, a.y, extra, s.muted());
    }
}
fn detail(text: &str, room: usize, tier: Tier) -> String {
    if room <= 3 || text.is_empty() {
        String::new()
    } else {
        format!(
            "{}{}",
            separator(tier),
            wrap::truncate_tail(text, room - 3, tier)
        )
    }
}

#[test]
fn air_row_uses_height_below_shell() {
    for (height, air) in [(22, false), (23, true), (34, true)] {
        let f = ScreenFrame::plan(Rect::new(0, 2, 80, height));
        assert_eq!(f.air_row.is_some(), air);
        assert_eq!(f.body.height, height - 2 - u16::from(air));
    }
}

//! Content sizing and controls shared by centered modal windows.

use ratatui_core::{buffer::Buffer, layout::Rect, style::Style, text::Line};

use super::{
    PAD_X, PAD_Y, Theme, active_selection,
    hit_map::{HitMap, HitTarget},
};

pub(crate) const MODAL_BUTTON_GAP: u16 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModalAir {
    pub pad_x: u16,
    pub pad_y: u16,
    pub block_gap: u16,
}

impl ModalAir {
    pub(crate) fn for_inner(
        inner: Rect,
        content_rows: u16,
        gap_slots: u16,
        content_cols: u16,
    ) -> Self {
        let padded = content_rows.saturating_add(2 * PAD_Y);
        let (pad_y, block_gap) = if inner.height >= padded.saturating_add(gap_slots) {
            (PAD_Y, 1)
        } else if inner.height >= padded {
            (PAD_Y, 0)
        } else {
            (0, 0)
        };
        let pad_x = if inner.width >= content_cols.saturating_add(2 * PAD_X) {
            PAD_X
        } else if inner.width >= content_cols.saturating_add(2) {
            1
        } else {
            0
        };
        Self {
            pad_x,
            pad_y,
            block_gap,
        }
    }

    pub(crate) fn content_rect(&self, inner: Rect) -> Rect {
        Rect::new(
            inner.x.saturating_add(self.pad_x),
            inner.y.saturating_add(self.pad_y),
            inner.width.saturating_sub(self.pad_x.saturating_mul(2)),
            inner.height.saturating_sub(self.pad_y.saturating_mul(2)),
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn popup_size(
    area: Rect,
    content_cols: u16,
    content_rows: u16,
    gap_slots: u16,
    min_w: u16,
    max_w: u16,
    min_h: u16,
    max_h: u16,
) -> (u16, u16) {
    let w = content_cols
        .saturating_add(2 * PAD_X)
        .saturating_add(2)
        .clamp(min_w, max_w)
        .min(area.width);
    let h = content_rows
        .saturating_add(2 * PAD_Y)
        .saturating_add(gap_slots)
        .saturating_add(2)
        .clamp(min_h, max_h)
        .min(area.height);
    (w, h)
}

pub(crate) struct ModalButton<'a> {
    pub label: &'a str,
    pub style: Style,
    pub hit: Option<HitTarget>,
}

pub(crate) fn render_centered_buttons(
    row: Rect,
    buf: &mut Buffer,
    buttons: &[ModalButton<'_>],
    mut hits: Option<&mut HitMap>,
) -> Vec<Rect> {
    let mut rects = Vec::new();
    if row.is_empty() {
        return rects;
    }
    let widths: Vec<_> = buttons.iter().map(|b| Line::raw(b.label).width()).collect();
    let labels: usize = widths.iter().sum();
    let total = |gap: u16| labels + buttons.len().saturating_sub(1) * usize::from(gap);
    let gap = [MODAL_BUTTON_GAP, 2]
        .into_iter()
        .find(|&g| total(g) <= usize::from(row.width))
        .unwrap_or(1);
    let mut cx = row.x + (usize::from(row.width).saturating_sub(total(gap)) / 2) as u16;
    for (btn, full_width) in buttons.iter().zip(widths) {
        if cx >= row.right() {
            break;
        }
        let (end, _) = buf.set_stringn(
            cx,
            row.y,
            btn.label,
            usize::from(row.right() - cx),
            btn.style,
        );
        let written = end.saturating_sub(cx);
        if written > 0
            && usize::from(written) == full_width
            && let Some(target) = btn.hit
        {
            let rect = Rect::new(cx, row.y, written, 1);
            if let Some(map) = hits.as_deref_mut() {
                map.push(rect, target);
            }
            rects.push(rect);
        }
        cx = end.saturating_add(gap);
    }
    rects
}

pub(crate) struct ModalCheckbox<'a> {
    pub label: &'a str,
    pub sublabel: Option<&'a str>,
    pub checked: bool,
    pub focused: bool,
}

pub(crate) fn render_checkbox(
    area: Rect,
    y: u16,
    buf: &mut Buffer,
    cb: &ModalCheckbox<'_>,
    theme: &Theme,
) -> u16 {
    if area.is_empty() || y < area.y || y >= area.bottom() {
        return 0;
    }
    let style = if cb.focused {
        active_selection(theme)
    } else {
        theme.text()
    };
    let mark = if cb.checked { 'x' } else { ' ' };
    buf.set_stringn(
        area.x,
        y,
        format!("[{mark}] {}", cb.label),
        usize::from(area.width),
        style,
    );
    if let Some(sub) = cb.sublabel
        && y + 1 < area.bottom()
    {
        if area.width > 4 {
            buf.set_stringn(
                area.x.saturating_add(4),
                y + 1,
                sub,
                usize::from(area.width - 4),
                theme.dim(),
            );
        }
        return 2;
    }
    1
}

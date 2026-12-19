#![deny(unsafe_code)]
//! Sheet geometry and painter: a page («лист») centred on a neutral canvas
//! («холст»). The page is told apart from the canvas only by the two fills
//! (`Theme::page` / `Theme::canvas`); nothing outlines it. A border may mark
//! a window or pane edge, never the sheet.
//!
//! Horizontal layout, left to right:
//! `[canvas][blame][gap 1][page: left edge | text | right padding | right slot][canvas]`
//! where the left edge is the page padding for prose, or the line-number
//! gutter for code (the gutter replaces the padding).

use ratatui_core::layout::Rect;

/// Text never narrower than this; padding keeps its size while text ≥ 60.
const MIN_TEXT: u16 = 20;
const KEEP_PADDING_TEXT: u16 = 60;
/// Blame width tiers: «дд.мм.гг Фамилия *», «дд.мм.гг *», tone only.
pub(crate) const BLAME_TIERS: [u16; 3] = [20, 10, 1];
/// Text may shrink to this to make room for the blame column.
const BLAME_MIN_TEXT: u16 = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SheetSpec {
    /// Requested text columns; 0 fills the window.
    pub text_width: u16,
    pub sheet_left_offset: i16,
    pub sheet_right_offset: i16,
    pub fit_to_window: bool,
    pub code: bool,
    pub pad_left: u16,
    pub pad_right: u16,
    pub pad_top: u16,
    pub pad_bottom: u16,
    /// Line-number gutter width; when non-zero it replaces `pad_left`.
    pub gutter: u16,
    /// Right slot inside the page (minimap, overview ruler).
    pub right_slot: u16,
    /// Requested blame column width (one of [`BLAME_TIERS`]), 0 when off.
    pub blame: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SheetPlan {
    pub area: Rect,
    pub page: Rect,
    pub gutter: Rect,
    pub text: Rect,
    pub right_slot: Rect,
    pub blame: Option<Rect>,
    /// Effective paddings after shrinking.
    pub pad_left: u16,
    pub pad_right: u16,
    /// The blame column was requested but did not fit (caller reports via M5).
    pub blame_hidden_reason: bool,
}

impl SheetPlan {
    /// The pane a text core draws into: gutter plus text rows.
    #[must_use]
    pub(crate) fn pane(&self) -> Rect {
        Rect::new(
            self.text.x - self.gutter.width,
            self.text.y,
            self.gutter.width + self.text.width,
            self.text.height,
        )
    }
}

/// Plan the sheet inside `area` (the whole body below the ribbon/toolbar).
#[must_use]
pub(crate) fn plan(area: Rect, spec: SheetSpec) -> SheetPlan {
    let w = area.width;
    let code = spec.code || spec.gutter > 0;
    let spare = w.saturating_sub(MIN_TEXT);
    let gutter = spec.gutter.min(spare);
    let slot = spec.right_slot.min(spare - gutter);
    let fixed = gutter + slot;
    let mut l = if code { 0 } else { spec.pad_left.min(16) };
    let mut r = spec.pad_right.min(if code { 2 } else { 16 });
    let requested = spec
        .text_width
        .max(MIN_TEXT)
        .saturating_add(fixed)
        .saturating_add(l + r);
    let left = if spec.sheet_left_offset == 0 {
        -i32::from(requested / 2)
    } else {
        i32::from(spec.sheet_left_offset)
    };
    let right = if spec.sheet_right_offset == 0 {
        i32::from(requested.div_ceil(2))
    } else {
        i32::from(spec.sheet_right_offset)
    };
    let asymmetric = spec.sheet_left_offset != 0 || spec.sheet_right_offset != 0;
    let fit = spec.fit_to_window || spec.text_width == 0;
    let desired = if fit {
        w
    } else {
        (right - left).clamp(0, 65535) as u16
    };
    let want = desired
        .saturating_sub(fixed)
        .saturating_sub(l + r)
        .max(MIN_TEXT);
    let keep = if fit {
        MIN_TEXT
    } else {
        want.min(KEEP_PADDING_TEXT)
    };
    let available = w - fixed;
    let mut canvas = if !fit && available.saturating_sub(l + r + 4) >= keep {
        4
    } else {
        0
    };
    if asymmetric && !fit && desired <= w {
        canvas = 0;
    }
    for cap in [2, 1, 0] {
        if available.saturating_sub(l + r) >= keep
            || (cap == 0 && available.saturating_sub(l + r) >= MIN_TEXT)
        {
            break;
        }
        l = l.min(cap);
        r = r.min(cap);
    }
    let mut width = available.saturating_sub(l + r + canvas);
    if !fit {
        width = width.min(want);
    }
    let mut sheet = fixed + l + r + width;
    let mut need = 0;
    // A narrower sheet with a readable date beats a full sheet with tint.
    for (tier, floor) in [
        (20, 60),
        (10, 60),
        (10, BLAME_MIN_TEXT),
        (1, BLAME_MIN_TEXT),
    ] {
        if tier > spec.blame {
            continue;
        }
        let shrink = (tier + 1).saturating_sub(w - sheet);
        if width.saturating_sub(shrink) >= floor {
            width -= shrink;
            sheet -= shrink;
            need = tier + 1;
            break;
        }
    }
    let origin = if asymmetric && !fit {
        (i32::from(w / 2) + left).max(0) as u16
    } else {
        (w - sheet) / 2
    };
    let x = area.x + origin.clamp(need, w - sheet);
    let page = Rect::new(x, area.y, sheet, area.height);
    let top = spec.pad_top.min(area.height.saturating_sub(1));
    let bottom = spec.pad_bottom.min((area.height - top).saturating_sub(1));
    let y = area.y + top;
    let rows = area.height - top - bottom;
    SheetPlan {
        area,
        page,
        gutter: Rect::new(x, y, gutter, rows),
        text: Rect::new(x + gutter + l, y, width, rows),
        right_slot: Rect::new(page.right() - slot, y, slot, rows),
        pad_left: l,
        pad_right: r,
        blame: (need > 0).then(|| Rect::new(x - need, area.y, need - 1, area.height)),
        blame_hidden_reason: spec.blame > 0 && need == 0,
    }
}

/// The navigation dock becomes an overlay when it cannot leave 60 text columns.
pub(crate) fn with_nav(area: Rect, nav: u16, spec: SheetSpec) -> SheetPlan {
    let dock = if area.width.saturating_sub(nav) >= 68 {
        nav
    } else {
        0
    };
    plan(
        Rect::new(area.x + dock, area.y, area.width - dock, area.height),
        spec,
    )
}

pub(crate) fn split(
    area: Rect,
    wide_gap: bool,
    mut source: SheetSpec,
    mut preview: SheetSpec,
) -> [SheetPlan; 2] {
    let gap = area.width.min(if wide_gap { 4 } else { 2 });
    let w = (area.width - gap) / 2;
    source.fit_to_window = true;
    source.code = true;
    preview.fit_to_window = true;
    preview.blame = 0;
    [
        plan(Rect::new(area.x, area.y, w, area.height), source),
        plan(
            Rect::new(area.x + w + gap, area.y, area.width - gap - w, area.height),
            preview,
        ),
    ]
}

#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;

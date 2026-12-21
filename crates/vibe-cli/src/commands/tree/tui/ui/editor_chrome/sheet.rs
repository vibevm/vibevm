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

use super::{
    contribution::LaneSet,
    panels::{Docks, PanelHost},
    problems::MarkKind,
};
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
    pub code: bool,
    pub docks: Docks,
    pub lanes: LaneSet,
    pub merged: bool,
    pub selection_in_change: bool,
    pub comment_overview: bool,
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
    /// Visible paper excludes the reserved overview or minimap lane.
    pub(crate) fn paper(&self) -> Rect {
        Rect {
            width: self.page.width.saturating_sub(self.right_slot.width),
            ..self.page
        }
    }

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
        code,
        docks: Docks::default(),
        lanes: LaneSet::default(),
        merged: false,
        selection_in_change: false,
        comment_overview: false,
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

pub(crate) fn gutter_width(lanes: LaneSet) -> u16 {
    let n = if lanes.line_number_digits == 0 {
        0
    } else {
        lanes.line_number_digits.max(3).saturating_add(1)
    };
    let w = n.saturating_add(
        u16::from(lanes.sign)
            + 4 * u16::from(lanes.checkbox)
            + u16::from(lanes.change)
            + u16::from(lanes.fold),
    );
    w.saturating_add(u16::from(w != 0))
}
/// Reserve from the document capabilities, never the number of marks on a line.
pub(crate) fn plan_with_panels(
    area: Rect,
    mut spec: SheetSpec,
    mut lanes: LaneSet,
    panels: &PanelHost,
) -> SheetPlan {
    let requested = panels.requested();
    let docks = panels.resolve(area.width, area.height.saturating_sub(12));
    let inner = Rect::new(
        area.x + docks.left,
        area.y,
        area.width - docks.left - docks.right,
        area.height - docks.bottom,
    );
    let paper = area
        .width
        .saturating_sub(requested.left)
        .saturating_sub(requested.right);
    let numbered = lanes.line_number_digits > 0 || spec.code || lanes.checkbox || lanes.fold;
    let original_blame = spec.blame;
    if paper <= 64 {
        spec.blame = spec.blame.min(1);
    }
    // Leave the prose origin aligned with the ruler when the overview
    // reserves the last canvas cell rather than a sheet lane.
    if !numbered && spec.blame == 20 && paper >= 110 && paper % 2 == 1 {
        spec.pad_left = spec.pad_left.saturating_sub(1);
    }
    let selecting = lanes.checkbox;
    if docks.right > 0 {
        spec.right_slot = spec
            .right_slot
            .min(super::super::editor::right_margin::collapsed_width(true));
    }
    let slot = spec.right_slot;
    let right = spec.pad_right;
    let fixed = |l| {
        if numbered {
            gutter_width(l)
        } else {
            spec.pad_left
        }
    };
    let need = |l, b: u16| {
        60u16
            .saturating_add(fixed(l))
            .saturating_add(right)
            .saturating_add(slot)
            .saturating_add(b)
            .saturating_add(u16::from(b > 0))
    };
    // Collapse the optional lanes before floating either panel. Once floated,
    // evaluate the lower blame tiers against the actual remaining paper.
    if spec.blame >= 20 && paper < need(lanes, 20) {
        spec.blame = 10;
    }
    if paper < need(lanes, spec.blame) {
        lanes.checkbox = false;
    }
    if paper < need(lanes, spec.blame) {
        lanes.fold = false;
    }
    let layout = |l: LaneSet| {
        let mut base = spec;
        let gutter = if numbered { gutter_width(l) } else { 0 };
        if gutter == 0 {
            return plan(inner, base);
        }
        // Start at the prose text anchor. Consume padding and then the left
        // canvas before allowing the text to move or lose any columns.
        base.gutter = 0;
        base.code = false;
        let mut result = plan(inner, base);
        let left = result.blame.map_or(inner.x, |b| inner.x + b.width + 1);
        if result.text.x.saturating_sub(left) >= gutter {
            let x = result.text.x - gutter;
            // Restoring the numbered gutter also restores the code ruler geometry.
            result.code = true;
            result.gutter = Rect::new(x, result.text.y, gutter, result.text.height);
            result.pad_left = 0;
            result.page.width = result.page.right() - x;
            result.page.x = x;
            if let Some(b) = &mut result.blame {
                b.x = x - b.width - 1;
            }
            result
        } else {
            base.gutter = gutter;
            base.code = true;
            plan(inner, base)
        }
    };
    let mut result = layout(lanes);
    let merged = lanes.sign
        && lanes.change
        && (if numbered {
            result.text.width < 60 && result.pad_right <= 1
        } else {
            result.pad_left == 1
        });
    if merged && numbered {
        let mut slim = lanes;
        slim.change = false;
        result = layout(slim);
    }
    result.merged = merged;
    result.selection_in_change = selecting && !lanes.checkbox && lanes.change;
    result.comment_overview = lanes.margin_comment && result.pad_right < 2;
    result.lanes = lanes;
    result.docks = docks;
    result.blame_hidden_reason = original_blame > 0 && result.blame.is_none();
    result
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MarginCells {
    pub sign: Option<u16>,
    pub change: Option<u16>,
    pub wrap: Option<u16>,
    pub scroll_left: Option<u16>,
    pub scroll_right: Option<u16>,
    pub comment: Option<u16>,
}
impl MarginCells {
    pub fn new(p: &SheetPlan) -> Self {
        let l = p.pad_left;
        let x = p.page.x;
        let last = (l > 0).then(|| x + l - 1);
        Self {
            sign: (l > 0).then_some(x),
            change: (l > 0).then(|| x + (l - 1).min(2)),
            wrap: (l > 0).then(|| x + (l - 1).min(3)),
            scroll_left: last,
            scroll_right: (p.pad_right > 0).then_some(p.text.right()),
            comment: (p.pad_right >= 2 && p.lanes.margin_comment).then(|| p.text.right() + 1),
        }
    }
    pub fn mark(
        self,
        sign: Option<MarkKind>,
        change: Option<MarkKind>,
        continued: bool,
        scrolled: bool,
    ) -> Vec<(u16, char, bool)> {
        let mut cells = Vec::new();
        if continued {
            if let Some(x) = self.wrap {
                cells.push((x, '↪', false));
            }
            return cells;
        }
        let mut marks = [(self.sign, sign), (self.change, change)];
        marks.sort_by_key(|(_, m)| m.map_or(255, MarkKind::priority));
        for (x, m) in marks {
            if let (Some(x), Some(m)) = (x, m)
                && !cells.iter().any(|c| c.0 == x)
                && !(scrolled && self.scroll_left == Some(x) && m.priority() >= 2)
            {
                let (g, inv) = m.sign();
                cells.push((x, g, inv));
            }
        }
        if scrolled
            && let Some(x) = self.scroll_left
            && !cells.iter().any(|c| c.0 == x)
        {
            cells.push((x, '‹', false));
        }
        cells
    }
    pub fn right(self, scrolled: bool, comment: bool, ascii: bool) -> Vec<(u16, char)> {
        let mut cells = vec![];
        if scrolled && let Some(x) = self.scroll_right {
            cells.push((x, '›'));
        }
        if comment && let Some(x) = self.comment {
            cells.push((x, if ascii { '"' } else { '†' }));
        }
        cells
    }
}
pub(crate) fn with_nav(area: Rect, nav: u16, spec: SheetSpec) -> SheetPlan {
    let dock = if area.width >= 110 && area.width.saturating_sub(nav) >= 68 {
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
    let compact = !wide_gap && area.width <= 80;
    let edge = u16::from(compact && area.width >= 4);
    let area = Rect::new(area.x + edge, area.y, area.width - 2 * edge, area.height);
    let gap = area.width.min(if wide_gap { 4 } else { 2 });
    let w = (area.width - gap) / 2;
    if compact {
        source.pad_right = 2;
        preview.pad_left = 2;
        preview.pad_right = 2;
    }
    // Keep the lock beyond the paper edge, over the preview slot.
    preview.right_slot = 1;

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

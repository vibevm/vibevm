//! Finder geometry and sliding chain, independent of provider data and I/O.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use ratatui_core::layout::Rect;

pub const MIN_COLUMN_WIDTH: u16 = 22;
pub const DUAL_SLOT_MIN_WIDTH: u16 = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnLayoutPlan {
    pub dual_pane: bool,
    pub requested_columns: u8,
    pub effective_columns: u8,
    pub clamped: bool,
    pub left_columns: Vec<Rect>,
    pub right_rect: Option<Rect>,
}

pub fn plan_columns(area: Rect, requested_columns: u8, focus: usize) -> ColumnLayoutPlan {
    let requested_columns = requested_columns.clamp(1, 3);
    if area.width < DUAL_SLOT_MIN_WIDTH {
        return ColumnLayoutPlan {
            dual_pane: false,
            requested_columns,
            effective_columns: 1,
            clamped: requested_columns > 1,
            left_columns: if focus == 0 { vec![area] } else { vec![] },
            right_rect: if focus == 0 { None } else { Some(area) },
        };
    }
    let left_width = |cols| {
        if cols == 1 {
            area.width / 2
        } else {
            (u32::from(area.width) * 2 / 3) as u16
        }
    };
    let mut cols = requested_columns;
    while cols > 1 && left_width(cols) / u16::from(cols) < MIN_COLUMN_WIDTH {
        cols -= 1;
    }
    let width = left_width(cols);
    let column_width = width / u16::from(cols);
    let left_columns = (0..cols)
        .map(|i| {
            let offset = u16::from(i) * column_width;
            Rect::new(
                area.x.saturating_add(offset),
                area.y,
                if i + 1 == cols {
                    width - offset
                } else {
                    column_width
                },
                area.height,
            )
        })
        .collect();
    ColumnLayoutPlan {
        dual_pane: true,
        requested_columns,
        effective_columns: cols,
        clamped: cols < requested_columns,
        left_columns,
        right_rect: Some(Rect::new(
            area.x.saturating_add(width),
            area.y,
            area.width - width,
            area.height,
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainEntry<Id> {
    pub id: Id,
    pub in_chain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainColumn<Id> {
    pub depth: usize,
    pub entries: Vec<ChainEntry<Id>>,
}

/// Each depth supplies siblings of chain[depth]. Only the trailing window is
/// requested from the provider, so deep chains do not materialize hidden levels.
pub fn build_sliding_chain<Id: Clone + Eq>(
    chain: &[Id],
    siblings_at: impl Fn(usize) -> Vec<Id>,
    visible_cols: usize,
) -> Vec<ChainColumn<Id>> {
    (chain.len().saturating_sub(visible_cols)..chain.len())
        .map(|depth| ChainColumn {
            depth,
            entries: siblings_at(depth)
                .into_iter()
                .map(|id| {
                    let in_chain = id == chain[depth];
                    ChainEntry { id, in_chain }
                })
                .collect(),
        })
        .collect()
}

pub fn adjust_tree_columns(current: u8, delta: i8) -> u8 {
    (i16::from(current.clamp(1, 3)) + i16::from(delta)).clamp(1, 3) as u8
}

#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect};

use super::{
    EditPolicy, FillerMapProjection, IdentityProjection, VirtualInsert, VirtualRow,
    VirtualRowProjection,
};
use crate::commands::tree::tui::{
    theme::{PaletteName, Role, Theme, Tier},
    ui::editor::{
        EditDelta,
        gutter::{GutterProvider, LineNumberGutter, LineNumberMode},
        right_margin::{MarginMarker, OverviewRulerMargin, RightMarginMode, RightMarginProvider},
    },
};

#[test]
fn edit_policy_enforces_regions_and_shifts_lines_on_delta() {
    assert!(EditPolicy::Editable.can_edit_range(0..10));
    assert!(!EditPolicy::ReadOnly.can_edit_range(0..1));

    let mut policy = EditPolicy::EditableRegions(vec![2..5, 10..12]);
    assert!(policy.can_edit_range(2..4));
    assert!(!policy.can_edit_range(1..3));
    assert!(!policy.can_edit_range(4..6));

    policy.shift_after_delta(EditDelta {
        start_line: 3,
        old_end_line: 3,
        new_end_line: 5,
        char_start: 0,
        old_char_len: 0,
        new_char_len: 10,
    });
    assert!(policy.can_edit_range(2..7));
    assert!(policy.can_edit_range(12..14));
}

#[test]
fn filler_map_projection_maps_diff_fillers_and_virtual_blocks_in_o_log_f() {
    let id = IdentityProjection;
    assert_eq!(id.total_rows(5), 5);
    assert_eq!(id.row_at(5, 3), Some(VirtualRow::DocLine(3)));
    assert_eq!(id.doc_line_to_vrow(5, 3), 3);

    let proj = FillerMapProjection::new(vec![
        VirtualInsert {
            after_line: Some(1),
            rows: vec![
                VirtualRow::Filler {
                    label: "deleted".into(),
                    height_index: 0,
                },
                VirtualRow::Filler {
                    label: "deleted".into(),
                    height_index: 1,
                },
            ],
        },
        VirtualInsert {
            after_line: Some(3),
            rows: vec![VirtualRow::BlockRow {
                owner_line: 3,
                block_id: 7,
                row_index: 0,
            }],
        },
    ]);
    // 5 doc lines + 2 fillers after line 1 + 1 image block row after line 3 = 8 virtual rows.
    assert_eq!(proj.total_rows(5), 8);
    assert_eq!(proj.doc_line_to_vrow(5, 0), 0);
    assert_eq!(proj.doc_line_to_vrow(5, 1), 1);
    assert_eq!(proj.doc_line_to_vrow(5, 2), 4);
    assert_eq!(proj.doc_line_to_vrow(5, 4), 7);
    assert!(matches!(proj.row_at(5, 2), Some(VirtualRow::Filler { .. })));
    assert_eq!(proj.nearest_doc_line(5, 2), Some(1));
    assert!(matches!(
        proj.row_at(5, 6),
        Some(VirtualRow::BlockRow { block_id: 7, .. })
    ));
    assert_eq!(proj.nearest_doc_line(5, 6), Some(3));
}

#[test]
fn gutter_and_right_margin_respect_modes_and_t0_ascii_fallback() {
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let abs = LineNumberGutter {
        mode: LineNumberMode::Absolute,
    };
    let mut out = String::new();
    let _ = abs.format_row(&VirtualRow::DocLine(9), 0, Some(9), 100, &t3, &mut out);
    assert!(out.contains("10"));
    out.clear();
    let _ = abs.format_row(&VirtualRow::DocLine(9), 1, Some(9), 100, &t3, &mut out);
    assert!(out.trim().is_empty());

    let off = OverviewRulerMargin {
        mode: RightMarginMode::Off,
    };
    assert_eq!(off.width(&t3), 0);

    let overview = OverviewRulerMargin {
        mode: RightMarginMode::Overview,
    };
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    assert!(overview.width(&t0) >= 1);
    let area = Rect::new(0, 0, overview.width(&t0), 10);
    let mut buf = Buffer::empty(area);
    overview.render_column(
        area,
        100,
        20,
        10,
        &[MarginMarker {
            kind: crate::commands::tree::tui::ui::editor::right_margin::MarkKind::Match,
            line: 50,
            role: Role::Accent,
        }],
        &t0,
        &mut buf,
    );
    for pos in area.positions() {
        assert!(buf[pos].symbol().is_ascii());
    }
}

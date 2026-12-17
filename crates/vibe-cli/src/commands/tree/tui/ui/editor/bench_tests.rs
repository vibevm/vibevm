#![deny(unsafe_code)]

use super::{EditorCommand::*, *};
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::time::Instant;

fn fixture(kib: usize) -> TextEditorWidget {
    let mut editor = TextEditorWidget::from_str(&format!("{}\n", "x".repeat(63)).repeat(kib * 16));
    let line = editor.document().len_lines() / 2;
    editor.restore_position(EditorPosition {
        line,
        col: 4,
        scroll_top: line.saturating_sub(3),
        view_mode: 0,
    });
    editor
}

#[test]
fn o1_edit_scroll_render_at_1k_100k_2m() {
    let area = Rect::new(0, 0, 120, 36);
    let theme = Theme::default();
    for kib in [1, 100, 2048] {
        let mut editor = fixture(kib);
        let mut buf = Buffer::empty(area);
        editor.draw(area, &theme, &mut buf);
        assert!((1..=36).contains(&editor.wrap_calls_last_frame()));
        assert!(editor.cursor_screen_pos().is_some());
        editor.draw(area, &theme, &mut buf);
        assert_eq!(editor.wrap_calls_last_frame(), 0);
        assert!(matches!(
            editor.execute(InsertChar('!')),
            EditorAction::Edited(_)
        ));
        editor.draw(area, &theme, &mut buf);
        assert_eq!(editor.wrap_calls_last_frame(), 1);
        assert_eq!(
            buf[(editor.cursor_screen_pos().unwrap().0 - 1, 3)].symbol(),
            "!"
        );
    }
}

#[test]
#[ignore = "release scaling benchmark"]
fn bench_editor_widget_scaling_1k_to_100m() {
    let area = Rect::new(0, 0, 120, 36);
    let theme = Theme::default();
    for kib in [1, 100, 2048, 102400] {
        let mut editor = fixture(kib);
        let mut buf = Buffer::empty(area);
        editor.draw(area, &theme, &mut buf);
        let initial = editor.position(0);
        let mut edits = Vec::new();
        let mut moves = Vec::new();
        for _ in 0..30 {
            if editor.position(0).line + 1 == editor.document().len_lines() {
                editor.restore_position(initial);
            }
            let start = Instant::now();
            editor.execute(InsertChar('!'));
            editor.execute(Backspace);
            editor.draw(area, &theme, &mut buf);
            edits.push(start.elapsed().as_nanos());
            let start = Instant::now();
            editor.execute(MoveDown);
            editor.draw(area, &theme, &mut buf);
            moves.push(start.elapsed().as_nanos());
        }
        for (label, mut samples) in [("edit", edits), ("move", moves)] {
            samples.sort_unstable();
            let median = (samples[14] + samples[15]) as f64 / 2000.;
            let p95 = samples[28] as f64 / 1000.;
            println!("{kib} KiB {label}: median={median} µs p95={p95} µs");
            assert!(p95 < 16_000.0);
        }
    }
}

#[test]
fn protected_neighbors_and_history_are_not_mutated() {
    let mut w = TextEditorWidget::from_str("a\nb");
    w.execute(InsertChar('!'));
    w.execute(MoveDown);
    w.execute(MoveLineStart);
    w.set_edit_policy(EditPolicy::EditableRegions(vec![1..2]));
    for cmd in [Undo, Backspace, MoveLineUp] {
        assert_eq!(w.execute(cmd), EditorAction::None);
        assert_eq!(w.document().version(), 1);
    }
    w.set_edit_policy(EditPolicy::Editable);
    w.execute(Undo);
    assert_eq!(w.document().line_text(0), "a");
    w.execute(Redo);
    assert_eq!(w.document().line_text(0), "!a");
}

#[test]
fn search_across_chunks_and_wrap_wide_cells() {
    let text = format!("{}b", "界".repeat(2000));
    let w = TextEditorWidget::from_str(&text);
    assert_eq!(w.search_raw(&text), Some(0..2001));
    let mut w = TextEditorWidget::from_str("界ab");
    w.set_chrome(false, false, false);
    w.set_wrap_mode(WrapMode::Char);
    w.execute(SelectRight);
    let area = Rect::new(4, 2, 2, 2);
    let mut buf = Buffer::empty(area);
    w.draw(area, &Theme::default(), &mut buf);
    assert_eq!(buf[(4, 2)].symbol(), "界");
    assert_eq!(buf[(5, 2)].symbol(), " ");
    assert_eq!(w.cursor_screen_pos(), Some((4, 3)));
}

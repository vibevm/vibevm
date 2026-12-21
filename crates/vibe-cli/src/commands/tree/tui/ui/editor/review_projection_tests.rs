#![deny(unsafe_code)]
use super::*;
fn theme(t: Tier) -> Theme {
    Theme::new(crate::commands::tree::tui::theme::PaletteName::Midnight, t)
}

fn map(old: &str, new: &str) -> LineMap {
    let base = CompareBase::default();
    let key = LineMapKey::new(0, 0, &base, 0);
    LineMap::compute(base, key, old, new, false)
}
fn review(old: &str, new: &str, t: Tier, width: u16) -> ReviewProjection {
    ReviewProjectionBuilder::new(
        &map(old, new),
        old,
        new,
        ReviewViewMode::Review,
        &theme(t),
        width,
    )
    .build()
}
#[test]
fn whole_lines_at_document_boundaries() {
    for (old, new, v, owner) in [
        ("x\na", "a", 0, 0),
        ("a\nx\nb", "a\nb", 1, 1),
        ("a\nx", "a", 1, 0),
        ("x", "", 0, 0),
    ] {
        let p = review(old, new, Tier::T0, 30);
        let n = Rope::from_str(new).len_lines();
        assert_eq!(p.projection.total_rows(n), n + 1);
        assert_eq!(p.projection.nearest_doc_line(n, v), Some(owner));
        assert!(matches!(
            p.projection.row_at(n, v),
            Some(VirtualRow::BlockRow { row_index: 0, .. })
        ));
        assert_eq!(
            p.renderer.0.values().next().unwrap()[0]
                .cells
                .iter()
                .map(|c| c.grapheme.as_str())
                .collect::<String>(),
            "[-x-]"
        );
    }
    assert_eq!(review("", "", Tier::T0, 10).projection.total_rows(1), 1);
    assert_eq!(base_line_number_digits(1000, 1), 4);
}
#[test]
fn page_scroll_and_caret_skip_deleted_blocks() {
    let mut w = TextEditorWidget::from_str("a\nb");
    review("a\nx\ny\nz\nb", "a\nb", Tier::T1, 20).install(&mut w);
    w.page.enabled = true;
    w.page.width = 20;
    assert_eq!(w.vertical_move(0, 0, 1, false, false), 2);
    assert_eq!(w.vertical_move(1, 0, 1, true, false), 0);
    w.scroll_visual_rows(2, false);
    assert_eq!(w.scroll_top(), 2);
    w.scroll_visual_rows(1, true);
    assert_eq!(w.scroll_top(), 1);
    let area = Rect::new(0, 0, 30, 3);
    w.set_chrome(false, false, false);
    let t = theme(Tier::T1);
    let mut buf = Buffer::empty(area);
    w.draw(area, &t, &mut buf);
    assert_eq!(w.hit_test(area, 0, 0, &t).unwrap().line, 1);
    assert!(w.first_rows.is_empty());
}
#[test]
fn review_does_not_change_raw_selection_or_search() {
    let new = "{+ [- new";
    let old = "{+ [- ghost";
    let mut w = TextEditorWidget::from_str(new);
    review(old, new, Tier::T0, 8).install(&mut w);
    let mut sel = w.selections.primary();
    sel.head = new.len();
    w.selections.set_primary(sel);
    assert_eq!(w.selected_raw_text(), new);
    assert!(w.search_raw("ghost").is_none());
    assert_eq!(w.search_raw("[-"), Some(3..5));
    for mode in [ReviewViewMode::Final, ReviewViewMode::Original] {
        let p = ReviewProjectionBuilder::new(&map(old, new), old, new, mode, &theme(Tier::T0), 8)
            .build();
        assert!(p.decorations.0.is_empty());
        assert!(p.renderer.0.is_empty());
    }
}

fn layout(text: &str, spans: &[DecorationSpan], width: u16) -> LaidOutLine {
    LaidOutLine::build(
        text,
        spans,
        RevealPolicy::NeverReveal,
        &[],
        WrapMode::Char,
        width,
        4,
        Style::new(),
    )
}
fn display(line: &LaidOutLine) -> String {
    line.rows
        .iter()
        .flat_map(|r| &r.cells)
        .map(|c| c.grapheme.as_str())
        .collect()
}
#[test]
fn tiered_ink_and_literal_delimiters() {
    let (a, b) = ("{+ [- old", "{+ [- new");
    for t in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let p = review(a, b, t, 30);
        let line = layout(b, &p.decorations.0[&0], 30);
        let cells = &line.rows[0].cells;
        let old = &cells[6];
        let new = cells.iter().find(|c| c.raw_char_end == 7).unwrap();
        assert_eq!(old.raw_char_start, old.raw_char_end);
        assert_eq!(line.visual_to_raw(0, 6), 6);
        if t == Tier::T0 {
            assert_eq!(display(&line), "{+ [- [-old-]{+new+}");
        } else {
            assert!(old.style.add_modifier.contains(Modifier::CROSSED_OUT));
            assert!(!old.style.add_modifier.contains(Modifier::DIM));
            assert!(!new.style.add_modifier.contains(Modifier::CROSSED_OUT));
            if t == Tier::T1 {
                assert!(new.style.add_modifier.contains(Modifier::UNDERLINED));
            } else {
                assert_ne!(old.style.bg, new.style.bg);
                assert!(old.style.fg.is_some());
            }
        }
    }
}
#[test]
fn graphemes_and_virtual_only_wraps() {
    let (a, b) = ("e\u{301}😀", "e😀");
    let p = review(a, b, Tier::T0, 30);
    assert_eq!(
        display(&layout(b, &p.decorations.0[&0], 30)),
        "[-e\u{301}-]{+e+}😀"
    );
    let mut w = TextEditorWidget::from_str("a\nb");
    let p = review("a\nlonglonglon b", "a\nb", Tier::T1, 4);
    p.install(&mut w);
    w.page.width = 4;
    w.page.enabled = true;
    w.set_wrap_mode(WrapMode::Char);
    assert_eq!(w.vertical_move(1, 0, 1, true, false), 0);
    assert_eq!(w.vertical_move(0, 0, 1, false, false), 2);
    w.scroll_visual_rows(3, false);
    assert_eq!((w.scroll_top, w.scroll_subrow), (1, 2));
}
#[test]
fn anchors_are_stable_even_in_empty_or_concealed_text() {
    let mut spans = vec![];
    let ink = Ink::new(&theme(Tier::T0));
    ink.inline(&mut spans, 0..0, "👋");
    let empty = layout("", &spans, 20);
    assert_eq!(display(&empty), "[-👋-]");
    assert_eq!(empty.raw_to_visual(0), (0, 6));
    spans.clear();
    ink.inline(&mut spans, 1..2, "x");
    ink.inline(&mut spans, 0..1, "");
    assert_eq!(display(&layout("ab", &spans, 30)), "{+a+}[-x-]{+b+}");
    spans.clear();
    ink.inline(&mut spans, 2..2, "x");
    spans.push(DecorationSpan {
        char_range: 0..3,
        kind: DecorationKind::Conceal,
        priority: 40,
        reveal_range: None,
        diagnostic: None,
        action: None,
    });
    let l = layout("abcd", &spans, 20);
    assert_eq!(display(&l), "[-x-]d");
    assert_eq!(l.visual_to_raw(0, 1), 3);
}

#[test]
fn channel_winners_and_spanning_selection() {
    use DecorationLayer::*;
    use ratatui_core::style::Color;
    let t = theme(Tier::T3);
    let mut spans = Vec::new();
    Ink::new(&t).inline(&mut spans, 1..2, "old");
    for (layer, style) in [
        (Match, Style::new().bg(Color::Blue)),
        (Link, Style::new().add_modifier(Modifier::UNDERLINED)),
        (
            Syntax,
            Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
        ),
        (CaretLine, Style::new().bg(Color::Yellow)),
    ] {
        spans.push(DecorationSpan {
            char_range: 0..2,
            kind: DecorationKind::Style(style),
            priority: layer.default_priority(),
            action: None,
            diagnostic: None,
            reveal_range: None,
        });
    }
    let line = layout("ab", &spans, 10);
    let row = &line.rows[0];
    let real = row.cells.last().unwrap().style;
    assert_eq!(real.bg, Some(Color::Blue));
    assert_eq!(real.fg, Some(Color::Green));
    assert!(
        real.add_modifier
            .contains(Modifier::UNDERLINED | Modifier::BOLD)
    );
    let area = Rect::new(0, 0, 10, 1);
    let mut buf = Buffer::empty(area);
    render::paint_row(&mut buf, area, row, 0, 0..2, &t, None);
    assert_eq!(buf[(1, 0)].bg, buf[(0, 0)].bg);
}

#[test]
fn deleted_block_strikes_content_not_indentation() {
    let line = "    archived: bool,";
    for tier in [Tier::T1, Tier::T2, Tier::T3] {
        let p = review(&format!("{line}\nkeep"), "keep", tier, 40);
        let cells = &p.renderer.0[&0][0].cells;
        assert_eq!(cells.len(), line.len());
        for (i, cell) in cells.iter().enumerate() {
            assert_eq!(
                cell.style.add_modifier.contains(Modifier::CROSSED_OUT),
                i >= 4,
                "{tier:?} {i}"
            );
        }
    }
}

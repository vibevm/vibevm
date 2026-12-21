#![deny(unsafe_code)]
use super::super::super::theme::PaletteName;
use super::*;
fn view(a: &str, b: &str) -> DiffViewState {
    DiffViewState::new(
        DiffDocument::compare(a, b, WhitespaceMode::None, false),
        DiffPrefs::default(),
        Some(Path::new("test.rs")),
    )
}
fn paint(v: &mut DiffViewState, w: u16, h: u16, t: Tier) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    v.draw(
        b.area,
        true,
        UiLang::En,
        &Theme::new(PaletteName::MisanthropicDark, t),
        &mut b,
    );
    b
}
fn line(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}
#[test]
fn exhaustive_shortest_edits() {
    let seq = |i: usize| format!("{i:b}").as_bytes()[1..].to_vec();
    for i in 1..128 {
        for j in 1..128 {
            let (a, b) = (seq(i), seq(j));
            let m = myers::matches(&a, &b);
            let mut lens = vec![0; b.len() + 1];
            for c in &a {
                let mut prev = 0;
                for (k, d) in b.iter().enumerate() {
                    let next = lens[k + 1];
                    lens[k + 1] = if c == d { prev + 1 } else { lens[k].max(next) };
                    prev = next;
                }
            }
            assert_eq!(m.len(), lens[b.len()], "{a:?} {b:?}");
            assert!(m.iter().all(|&(x, y)| a[x] == b[y]));
            assert!(m.windows(2).all(|p| p[0].0 < p[1].0 && p[0].1 < p[1].1));
        }
    }
}
#[test]
fn layout_boundaries_and_notice() {
    use DiffLayout::*;
    for (w, l, n) in [
        (116, SideBySideFull, 51),
        (115, SideBySideCompact, 53),
        (80, SideBySideCompact, 36),
        (79, Unified, 68),
        (52, Unified, 41),
        (51, UnifiedCompact, 45),
    ] {
        assert_eq!(DiffLayout::for_width(w, DiffViewMode::Auto), l);
        assert_eq!(l.code_each(w), n);
    }
    let mut v = view("a", "b");
    v.set_viewport(Rect::new(2, 2, 71, 7));
    assert_eq!(
        v.toggle_mode(75, false, UiLang::En).as_deref(),
        Some("Side-by-side does not fit: needs 80 cols, have 71")
    );
    assert!(v.toggle_mode(75, true, UiLang::Ru).unwrap().contains("f —"));
    v.set_viewport(Rect::new(0, 0, 80, 7));
    assert!(v.toggle_mode(84, false, UiLang::En).is_none());
    assert_eq!(v.layout, Unified);
}
#[test]
fn late_selection_preserves_context_and_viewport() {
    let mut v = view("a\nb\nc\nd\ne\n", "a\nb\nC\nd\ne\n");
    v.set_viewport(Rect::new(0, 0, 60, 2));
    v.next_hunk();
    v.down();
    let before = (
        v.document().unwrap().clone(),
        v.projection.rows.clone(),
        v.cursor,
        v.scroll,
    );
    let mut overlay = SelectionOverlay::default();
    overlay.hunks.insert(
        0,
        HunkCheckbox {
            state: CheckState::Partial,
            expanded: true,
            hunk_indices: vec![0],
        },
    );
    overlay.lines.insert((Some(3), None), LineCheckbox(true));
    v.attach_selection_overlay(overlay);
    assert_eq!(
        before,
        (
            v.document().unwrap().clone(),
            v.projection.rows.clone(),
            v.cursor,
            v.scroll
        )
    );
    assert_eq!(v.click(0, 1), Some(DiffHit::Line((Some(3), None))));
    assert_eq!(v.click(0, 0), Some(DiffHit::Hunk(0)));
}
#[test]
fn monochrome_words_and_cursor() {
    let mut v = view("let old = 1;", "let new = 1;");
    v.down();
    let b = paint(&mut v, 80, 3, Tier::T0);
    let s = line(&b, 1);
    assert!(s.contains("[-old-]") && s.contains("{+new+}"), "{s}");
    assert!(s.starts_with('~'));
    assert_eq!(b[(38, 1)].symbol(), ">");
    assert_eq!(b[(37, 1)].symbol(), "|");
    for (needle, modifier) in [("old", Modifier::UNDERLINED), ("new", Modifier::BOLD)] {
        let c = &b[(s.find(needle).unwrap() as u16, 1)];
        assert!(c.modifier.contains(modifier));
        assert!(!c.modifier.contains(Modifier::REVERSED));
    }
    v.toggle_word_diff();
    assert!(!line(&paint(&mut v, 80, 3, Tier::T0), 1).contains("[-"));
}
#[test]
fn folded_navigation() {
    let s = "x\n".repeat(10);
    let mut v = view(&format!("{s}old\n{s}end"), &format!("{s}new\n{s}done"));
    v.set_viewport(Rect::new(0, 0, 60, 4));
    assert_eq!(v.prev_hunk(), HunkNavOutcome::BoundaryPrevFile);
    assert_eq!(v.click(2, 3), Some(DiffHit::Fold(3)));
    assert!(v.toggle_fold());
    let n = v.projection.rows.len();
    v.toggle_all_folds();
    assert_eq!(v.projection.rows.len(), n + 8);
    v.toggle_all_folds();
    assert_eq!(v.next_hunk(), HunkNavOutcome::Moved);
    assert_eq!(v.current_right_line(), Some(11));
    v.next_hunk();
    assert_eq!(v.next_hunk(), HunkNavOutcome::BoundaryNextFile);
    v.adjust_context(100);
    assert_eq!(v.prefs.context_lines, 50);
    v.adjust_context(-100);
    assert_eq!(v.prefs.context_lines, 0);
    v.home();
    v.wheel(4);
    assert_eq!(v.scroll, 4);
}
#[test]
fn whitespace_preserves_source() {
    for (a, b, mode) in [
        ("line  ", "line", WhitespaceMode::Trailing),
        ("a b", "ab", WhitespaceMode::All),
        ("\nx", "x", WhitespaceMode::BlankLines),
    ] {
        let DiffLimitState::Ready(d) = DiffDocument::compare(a, b, mode, false) else {
            panic!()
        };
        assert!(d.changes.is_empty());
        assert_eq!(d.old[0].text, a.lines().next().unwrap());
    }
    assert_eq!(view("a\n", "a").document().unwrap().changes.len(), 1);
}
#[test]
fn patch_coordinates() {
    let DiffLimitState::Ready(d) = DiffDocument::from_patch(
        "diff --git a/x b/x\n@@ -13,3 +14,3 @@ name\n a\n-b\n+c\n d\n@@ -88,0 +90 @@\n+more",
        false,
    ) else {
        panic!()
    };
    assert_eq!(d.changes.len(), 2);
    assert_eq!(d.coordinates(d.pairs[1]), (Some(14), Some(15)));
    assert_eq!(d.coordinates(d.pairs[3]), (None, Some(90)));
    assert_eq!(d.changes[1].start_old, 88);
}
#[test]
fn limits_and_show_anyway() {
    let compare = |s: &str, show| DiffDocument::compare(s, "", WhitespaceMode::None, show);
    assert!(matches!(compare("\0", false), DiffLimitState::Binary));
    let soft = "a\n".repeat(DEFAULT_DIFF_MAX_LINES + 1);
    let mut v = DiffViewState::new(compare(&soft, false), Default::default(), None);
    assert!(line(&paint(&mut v, 80, 4, Tier::T3), 2).contains("Enter: Show anyway"));
    assert!(matches!(compare(&soft, true), DiffLimitState::Ready(_)));
    assert!(matches!(
        compare(&"x".repeat(HARD_DIFF_MAX_BYTES + 1), true),
        DiffLimitState::TooLarge {
            hard_capped: true,
            ..
        }
    ));
}
#[test]
fn only_visible_lines_are_cached() {
    let mut v = view(&"let old = 1;\n".repeat(40), &"let new = 1;\n".repeat(40));
    let b = paint(&mut v, 116, 3, Tier::T3);
    assert_eq!(v.words.entries.len(), 2);
    assert_eq!(v.syntax.lines.len(), 4);
    assert!(
        v.syntax.lines[&(true, 0)]
            .iter()
            .any(|r| r.1 == SyntaxToken::Keyword)
    );
    assert_eq!(b[(57, 1)].symbol(), "│");
    for w in 0..120 {
        paint(&mut v, w, 3, Tier::T0);
    }
}

#[test]
fn route_clips_and_pans_in_lockstep() {
    for (width, height, mode) in [
        (120, 36, DiffViewMode::SideBySide),
        (80, 24, DiffViewMode::Unified),
    ] {
        let old = format!("{}Policy::Legacy", " ".repeat(65));
        let mut v = DiffViewState::new(
            DiffDocument::compare(
                &old,
                &old.replace("Legacy", "Strict"),
                WhitespaceMode::None,
                false,
            ),
            DiffPrefs {
                view_mode: mode,
                ..Default::default()
            },
            Some(Path::new("route.rs")),
        );
        for (tier, edge) in [(Tier::T3, "»"), (Tier::T0, "*")] {
            let b = paint(&mut v, width, height, tier);
            let text = line(&b, 1) + &line(&b, 2);
            assert_eq!(text.matches(edge).count(), 2);
            if mode == DiffViewMode::SideBySide {
                assert_eq!(text.matches('~').count(), 2);
            } else {
                assert!(text.contains('-') && text.contains('+'));
            }
        }
        for _ in 0..8 {
            v.pan_right();
        }
        let b = paint(&mut v, width, height, Tier::T3);
        let text = line(&b, 1) + &line(&b, 2);
        assert!(
            text.contains("Policy::Legacy") && text.contains("Policy::Strict"),
            "{text}"
        );
        for _ in 0..11 {
            v.pan_right();
        }
        let b = paint(&mut v, width, height, Tier::T3);
        assert_eq!((line(&b, 1) + &line(&b, 2)).matches("«").count(), 2);
        v.pan_left();
        assert_eq!(v.pan, 72);
    }
}
#[test]
fn clipped_mono_words_keep_openers() {
    let mut v = view("let x = legacy_policy;", "let x = strict_policy;");
    let b = paint(&mut v, 22, 4, Tier::T0);
    assert!(line(&b, 1).ends_with("[-legac*"));
    assert!(line(&b, 2).ends_with("{+stric*"));
}

#[test]
fn mono_cursor_sign_and_clip_have_distinct_columns() {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    for (kind, sign) in [
        (DiffKind::Removed, "-"),
        (DiffKind::Added, "+"),
        (DiffKind::Modified, "~"),
        (DiffKind::Conflict, "!"),
        (DiffKind::Context, " "),
    ] {
        for (pan, words, edges) in [
            (0, vec![], ("a", ">")),
            (0, vec![8..9], ("a", "*")),
            (6, vec![0..1, 12..13], ("*", "*")),
            (6, vec![], ("g", ">")),
        ] {
            let mut b = Buffer::empty(Rect::new(0, 0, 9, 1));
            let mut painter = LinePainter::new(&theme, CursorState::Active, &mut b, pan);
            painter.gutter(Rect::new(0, 0, 4, 1), &format!(" 4 {sign}"), kind);
            painter.body(
                Rect::new(4, 0, 5, 1),
                kind,
                false,
                "abcdefghijklmno",
                &[],
                &words,
            );
            assert_eq!((b[(0, 0)].symbol(), b[(3, 0)].symbol()), (">", sign));
            assert_eq!((b[(4, 0)].symbol(), b[(8, 0)].symbol()), edges);
        }
    }
}

fn blame_row() -> blame::BlameGutterRow {
    blame::BlameGutterRow {
        date: "01.01.26".into(),
        author: "A 長長長長長長".into(),
        oid: Some("abc".into()),
        latest: true,
        ..Default::default()
    }
}
#[test]
fn blame_cells_are_display_sized() {
    use unicode_width::UnicodeWidthStr;
    for w in [20, 10, 1] {
        let s = blame::format_blame_cell(&blame_row(), w, true);
        assert_eq!(s.width(), w as usize);
        assert!(s.ends_with("*"));
    }
    let local = blame::BlameGutterRow {
        uncommitted: true,
        ..Default::default()
    };
    assert_eq!(blame::format_blame_cell(&local, 10, true).trim(), "вы");
}
#[test]
fn blame_sbs_exact_boundary_and_checkbox_offsets() {
    for checks in [0, 4] {
        let mut v = view("old", "new");
        if checks > 0 {
            let mut overlay = SelectionOverlay::default();
            overlay.hunks.insert(
                0,
                HunkCheckbox {
                    state: CheckState::All,
                    expanded: true,
                    hunk_indices: vec![0],
                },
            );
            v.attach_selection_overlay(overlay);
        }
        v.toggle_blame(UiLang::En);
        v.blame_rows = vec![Some(blame_row())];
        let b = paint(&mut v, 115, 4, Tier::T0);
        assert!(!line(&b, 1).contains("01.01.26"));
        assert!(v.blame_notice.take().unwrap().contains("Unified"));
        paint(&mut v, 115, 4, Tier::T0);
        assert!(v.blame_notice.is_none());
        for old in [true, false] {
            v.blame_side_is_old = old;
            let b = paint(&mut v, 116, 4, Tier::T0);
            let slot = v.blame_slot(checks);
            assert_eq!(slot.width, if checks > 0 { 10 } else { 20 });
            assert_eq!(
                v.layout.code_each(116 - checks - slot.width - 1),
                if checks > 0 { 44 } else { 41 }
            );
            assert_eq!(b[(slot.x, 1)].symbol(), "0");
            assert!(v.blame_hit(slot.x, 1).is_some());
            assert!(v.blame_hit(slot.x, 0).is_none());
            assert!(v.blame_hit(slot.right(), 1).is_none());
        }
    }
}
#[test]
fn unified_blame_uses_revision_coordinate() {
    let mut v = view("same\n", "added\nsame\n");
    v.blame_rows = vec![Some(blame_row())];
    v.toggle_blame(UiLang::En);
    for w in [45, 70] {
        let b = paint(&mut v, w, 5, Tier::T3);
        assert!(v.blame_at(1).is_none());
        assert!(!line(&b, 1).contains("01.01.26"));
        assert!(line(&b, 2).contains("01.01.26"));
        assert_eq!(v.blame_at(2).unwrap().oid.as_deref(), Some("abc"));
    }
}

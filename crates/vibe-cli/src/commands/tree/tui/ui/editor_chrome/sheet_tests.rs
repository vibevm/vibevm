#![deny(unsafe_code)]
use super::*;

fn prose(text: u16) -> SheetSpec {
    SheetSpec {
        text_width: text,
        pad_left: 4,
        pad_right: 4,
        pad_top: 1,
        pad_bottom: 1,
        ..Default::default()
    }
}

#[test]
fn prose_sheet_centres_and_shrinks_like_the_brief() {
    // 120: sheet 86 (4 + 78 + 4), canvas 17 per side.
    let p = plan(Rect::new(0, 0, 120, 30), prose(78));
    assert_eq!(
        (p.page.x, p.page.width, p.text.x, p.text.width),
        (17, 86, 21, 78)
    );
    assert_eq!((p.text.y, p.text.height), (1, 28), "both margins reserved");
    // 80: canvas 2, padding 4, text 68.
    let p = plan(Rect::new(0, 0, 80, 24), prose(78));
    assert_eq!((p.page.x, p.page.width, p.text.width), (2, 76, 68));
    assert_eq!((p.text.y, p.text.height), (1, 22), "both margins reserved");
    // 64: no canvas, padding 2, text 60.
    let p = plan(Rect::new(0, 0, 64, 24), prose(78));
    assert_eq!(
        (p.page.x, p.page.width, p.pad_left, p.text.width),
        (0, 64, 2, 60)
    );
    // Very narrow: text never below 20.
    let p = plan(Rect::new(0, 0, 22, 10), prose(78));
    assert_eq!((p.pad_left, p.text.width), (1, 20));
}

#[test]
fn gutter_replaces_left_padding_for_code() {
    let spec = SheetSpec {
        text_width: 100,
        pad_right: 2,
        pad_top: 1,
        gutter: 5,
        right_slot: 2,
        ..Default::default()
    };
    let p = plan(Rect::new(0, 1, 120, 30), spec);
    assert_eq!(p.page.width, 109);
    assert_eq!(p.gutter.x, p.page.x);
    assert_eq!(
        p.text.x,
        p.gutter.right(),
        "no padding between gutter and text"
    );
    assert_eq!(p.right_slot.right(), p.page.right());
    assert_eq!(p.pane(), Rect::new(p.page.x, 2, 105, 29));
}

#[test]
fn blame_slot_lives_on_the_canvas_left_of_the_sheet() {
    // 120 columns: the centred sheet (x 17) is shifted right to leave 20 + gap 1.
    let p = plan(
        Rect::new(0, 0, 120, 30),
        SheetSpec {
            blame: 20,
            ..prose(78)
        },
    );
    assert_eq!(p.blame, Some(Rect::new(0, 0, 20, 30)));
    assert_eq!((p.page.x, p.page.width), (21, 86), "sheet keeps its size");
}
#[test]
fn all_blame_tiers_and_docks() {
    let spec = SheetSpec {
        blame: 20,
        ..prose(78)
    };
    for (w, nav, b, s, t) in [
        (160, 24, 20, 86, 78),
        (160, 0, 20, 86, 78),
        (120, 24, 20, 75, 67),
        (120, 0, 20, 86, 78),
        (80, 24, 10, 69, 61),
        (80, 0, 10, 69, 61),
        (100, 0, 20, 79, 71),
        (50, 0, 1, 48, 46),
    ] {
        let p = with_nav(Rect::new(0, 0, w, 24), nav, spec);
        assert_eq!(
            (p.blame.unwrap().width, p.page.width, p.text.width),
            (b, s, t),
            "{p:?}"
        );
    }
    for (w, b, t) in [(160, Some(10), 61), (120, Some(10), 41), (80, None, 32)] {
        let [p, q] = split(
            Rect::new(0, 0, w, 24),
            false,
            SheetSpec { gutter: 5, ..spec },
            spec,
        );
        assert_eq!((p.blame.map(|r| r.width), p.text.width), (b, t));
        assert_eq!(p.blame_hidden_reason, b.is_none());
        assert_eq!(q.page.x - p.page.right(), 2);
    }
}
#[test]
fn fit_and_offsets() {
    for w in 0..=120 {
        let area = Rect::new(3, 3, w, 24);
        let p = plan(
            area,
            SheetSpec {
                fit_to_window: true,
                ..prose(78)
            },
        );
        assert_eq!(p.page, area);
        assert!(p.text.width >= 20.min(w));
        if w >= 68 {
            assert_eq!(p.text.width, w - 8);
        }
    }
    let p = plan(
        Rect::new(0, 0, 120, 24),
        SheetSpec {
            sheet_left_offset: -35,
            sheet_right_offset: 45,
            ..prose(78)
        },
    );
    assert_eq!((p.page.x, p.page.width, p.text.width), (25, 80, 72));
}

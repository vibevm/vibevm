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
    for (w, b, t) in [(160, Some(10), 61), (120, Some(10), 41), (80, None, 31)] {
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

use super::super::{contribution::*, panels::*, problems::ProblemSeverity};
struct Xml;
impl AnnotationProvider for Xml {
    fn annotation(&self, _: usize) -> Option<LineAnnotation> {
        Some(LineAnnotation {
            source: AnnotationSource::Commit,
            author: "Editor".into(),
            date: "20.12.26".into(),
            age: 1,
            uncommitted: false,
            latest: true,
        })
    }
}
impl EditorShellContribution for Xml {
    fn left_lanes(&self) -> LaneSet {
        LaneSet {
            sign: true,
            fold: true,
            ..LaneSet::numbered(400)
        }
    }
    fn panels(&self) -> Vec<PanelProvider> {
        use PanelSide::*;
        [("tree", Left), ("attributes", Right), ("problems", Bottom)]
            .map(|(id, side)| PanelProvider::new(id, side, id.into()))
            .into()
    }
    fn outline(&self) -> Vec<OutlineNode> {
        vec![OutlineNode {
            kind: OutlineKind::Element,
            key: "root".into(),
            bytes: 0..18,
            lines: 0..3,
            label: "root".into(),
            children: vec![OutlineNode {
                kind: OutlineKind::Element,
                key: "a".into(),
                label: "a".into(),
                bytes: 7..11,
                lines: 1..2,
                children: vec![],
            }],
        }]
    }
    fn markup_levels(&self) -> (Vec<MarkupLevel>, usize) {
        use MarkupVisibility::*;
        (
            [
                ("hidden", Hidden),
                ("caret", AtCaret),
                ("blocks", Blocks),
                ("all", All),
            ]
            .map(|(id, visibility)| MarkupLevel {
                id,
                label_en: id,
                label_ru: id,
                visibility,
            })
            .into(),
            2,
        )
    }
    fn focus_region(&self, _: CaretContext) -> Option<std::ops::Range<usize>> {
        Some(7..11)
    }
    fn wrap_policy(&self) -> WrapPolicy {
        WrapPolicy::Code {
            continuation_indent: 4,
        }
    }
    fn annotations(&self) -> Option<&dyn AnnotationProvider> {
        Some(self)
    }
}
#[test]
fn every_width_and_document() {
    let xml: &dyn EditorShellContribution = &Xml;
    assert_eq!(xml.markup_levels().0.len(), 4);
    assert_eq!(
        xml.outline()[0].children[0].bytes,
        xml.focus_region(Default::default()).unwrap()
    );
    assert!(xml.annotations().unwrap().annotation(0).is_some());
    let live = LaneSet {
        margin_comment: true,
        ..LaneSet::default()
    };
    let source = LaneSet::numbered(100);
    let code = LaneSet {
        checkbox: true,
        change: true,
        margin_comment: true,
        ..xml.left_lanes()
    };
    assert_eq!(gutter_width(code), 12);
    for w in 60..=200 {
        let area = Rect::new(3, 4, w, 36);
        for open in [true, false] {
            let mut host = PanelHost {
                providers: xml.panels(),
                ..Default::default()
            };
            if open {
                for id in ["tree", "attributes", "problems"] {
                    assert!(host.open(id));
                }
                host.state.bottom_pinned = true;
            }
            for blame in [0, 20] {
                let spec = SheetSpec { blame, ..prose(78) };
                let layout = |l| plan_with_panels(area, spec, l, &host);
                let base = layout(live);
                assert_eq!(base.text, layout(LaneSet { sign: true, ..live }).text);
                for lanes in [live, source, code, xml.left_lanes()] {
                    let p = layout(lanes);
                    assert_eq!(p.docks.left, if open && w >= 110 { 24 } else { 0 });
                    assert_eq!(p.docks.right, if open && w >= 124 { 32 } else { 0 });
                    assert!(
                        p.text.width >= 40 && p.text.right() <= area.right() - p.docks.right,
                        "{p:?}"
                    );
                    assert!(p.page.x >= area.x + p.docks.left);
                    if let Some(b) = p.blame {
                        assert_eq!(b.right() + 1, p.page.x);
                        assert!(b.x >= area.x + p.docks.left);
                    }
                    if lanes.line_number_digits != 0 {
                        assert!(p.gutter.width >= 5);
                        assert_eq!(p.gutter.right(), p.text.x);
                    }
                    if lanes == code && !p.lanes.fold {
                        assert!(!p.lanes.checkbox);
                    }
                    if lanes == source
                        && blame == 0
                        && base.text.x >= base.area.x + gutter_width(source)
                    {
                        assert_eq!(base.text, p.text, "F3/Zen {w}");
                    }
                }
            }
        }
    }
}
#[test]
fn compact_split() {
    for w in [80, 120] {
        let [a, b] = split(
            Rect::new(0, 0, w, 25),
            w >= 120,
            SheetSpec {
                gutter: 5,
                ..prose(78)
            },
            prose(78),
        );
        if w == 80 {
            assert_eq!((a.text.width, b.text.width), (31, 33));
        } else {
            assert!(a.text.width >= 41 && b.text.width >= 41);
        }
    }
}
#[test]
fn margin_cells_and_priority() {
    use MarkKind::*;
    let mut p = plan(Rect::new(0, 0, 120, 28), prose(78));
    p.lanes.margin_comment = true;
    let c = MarginCells::new(&p);
    assert_eq!((c.sign, c.change, c.wrap), (Some(17), Some(19), Some(20)));
    assert_eq!(c.right(true, true, true), vec![(99, '›'), (100, '"')]);
    for l in [0, 1, 2] {
        p.pad_left = l;
        let c = MarginCells::new(&p);
        let marks = c.mark(
            Some(Problem(ProblemSeverity::Warning)),
            Some(Change('~')),
            false,
            true,
        );
        assert_eq!(marks.len(), l as usize);
        if l > 0 {
            assert_eq!(marks.last().unwrap().1, '‹');
            assert_eq!(c.mark(None, None, true, false)[0].1, '↪');
        }
        if l == 1 {
            assert_eq!(
                c.mark(Some(Bookmark(Some('b'))), Some(Change('~')), false, false),
                vec![(17, 'b', true)]
            );
        }
    }
}

#[test]
fn asymmetric_dock_and_blame_share_the_actual_left_edge() {
    let mut host = PanelHost {
        providers: Xml.panels(),
        ..Default::default()
    };
    host.open("tree");
    let spec = SheetSpec {
        sheet_left_offset: -60,
        sheet_right_offset: 26,
        blame: 20,
        ..prose(78)
    };
    let p = plan_with_panels(Rect::new(8, 3, 150, 30), spec, LaneSet::default(), &host);
    assert_eq!(p.blame.unwrap().x, 32);
    assert_eq!(p.page.x, 53);
    assert_eq!(p.text.width, 78);
}
#[test]
fn ladder_releases_selection_before_fold() {
    let lanes = LaneSet {
        change: true,
        checkbox: true,
        ..Xml.left_lanes()
    };
    let layout = |w| {
        plan_with_panels(
            Rect::new(0, 0, w, 36),
            SheetSpec {
                blame: 20,
                ..prose(78)
            },
            lanes,
            &PanelHost::default(),
        )
    };
    let p = layout(90);
    assert_eq!(p.blame.unwrap().width, 10);
    assert!(p.lanes.checkbox && p.lanes.fold);
    let p = layout(85);
    assert!(p.selection_in_change && p.lanes.fold);
    let p = layout(80);
    assert!(p.selection_in_change && !p.lanes.fold);
    assert_eq!(layout(54).blame.unwrap().width, 1);
    assert!(layout(45).blame_hidden_reason);
}

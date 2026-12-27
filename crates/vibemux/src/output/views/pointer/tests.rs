#![deny(unsafe_code)]
use super::*;
#[test]
fn floating_move_and_resize_only_release_on_enter() {
    let layout = wm::ArrangementIntention::new(wm::DesktopIntention::Floating(Default::default()));
    let area = R::new(0, 0, 80, 24);
    let initial = R::new(4, 3, 32, 12);
    for finish in [K::Esc, K::Enter] {
        let mut pointer = Pointer::default();
        let mut out = Pending::default();
        for (start, key, resize) in [
            (true, K::Right, false),
            (false, K::Down, true),
            (false, finish, false),
        ] {
            // Every tick starts from the unchanged server projection.
            let mut p = wm::project(
                &layout,
                wm::Size { cols: 80, rows: 24 },
                Default::default(),
                1,
                wm::DEFAULT_MIN_TILE,
            );
            p.tiles = vec![ProjectedTile::Window {
                id: 1,
                rect: initial,
                floating: true,
            }];
            pointer.project(&mut p, area);
            pointer.keyboard_move(
                &mut p,
                PaneId(1),
                start,
                (Some(key), resize),
                (true, &layout.desktop),
                &mut out,
            );
            assert!(out.script.is_none());
            if key == K::Enter {
                assert_eq!(pointer.released, Some((PaneId(1), R::new(5, 3, 32, 13))));
            } else {
                assert!(pointer.released.is_none());
            }
            if key == K::Esc {
                assert_eq!(p.tiles[0].rect(), initial);
            }
        }
        assert!(pointer.moving.is_none());
    }
}

#[test]
fn hud_expires_and_respects_reduced_motion() {
    use vibe_mux::wm::{
        ArrangementIntention, DesktopIntention,
        split::{Preset, SplitNode},
    };
    let layout = ArrangementIntention::new(DesktopIntention::Tiled(
        SplitNode::preset(Preset::Main, &[1, 2, 3, 4]).unwrap(),
    ));
    let mut pointer = Pointer::default();
    let d = Display {
        width: 80,
        height: 24,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let compositor = Compositor::new(d.tier);
    let p = wm::project(
        &layout,
        wm::Size { cols: 80, rows: 24 },
        Default::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let mut b = Buffer::empty(Rect::new(0, 0, 80, 24));
    pointer.last = Some(wm::Size {
        cols: 120,
        rows: 36,
    });
    pointer.decorate(d, &p, &mut b, &compositor, true);
    assert!(
        b.content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .contains("120×36 → 80×24")
    );
    pointer.hud.as_mut().unwrap().0 -= std::time::Duration::from_secs(2);
    pointer.decorate(d, &p, &mut b, &compositor, false);
    assert!(pointer.hud.is_none());
}

#[test]
fn border_commits_once_on_release() {
    use wm::{ArrangementIntention, DesktopIntention, split::SplitNode};
    let mut tree = SplitNode::Leaf(1);
    tree.hsplit(1, 2);
    let p = wm::project(
        &ArrangementIntention::new(DesktopIntention::Tiled(tree)),
        wm::Size {
            cols: 120,
            rows: 36,
        },
        Default::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let mut v = Views::default();
    v.load_config(d);
    v.pointer.area = p.work_area;
    let mut state = ShellState::default();
    let mut out = Pending::default();
    let r = p.tiles[0].rect();
    let x = r.x + r.width - 1;
    v.pointer_event((0, x, 5), &p, &mut state, &mut out, d);
    for dx in [1, 3, 2, 4, 5] {
        v.pointer_event((1, x + dx, 5), &p, &mut state, &mut out, d);
        assert_eq!(v.pointer.border.unwrap().x, x + dx);
        assert!(out.script.is_none());
    }
    v.pointer_event((2, x + 5, 5), &p, &mut state, &mut out, d);
    assert_eq!(out.script.take().as_deref(), Some("resize-pane -t %1 -R 5"));
    v.pointer_event((2, x + 5, 5), &p, &mut state, &mut out, d);
    assert!(out.script.is_none());
}

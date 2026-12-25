use proptest::prelude::*;
use vibe_mux::wm::{
    floating::{Anchor, FloatingAnchor},
    grid::GridSpec,
    split::{Axis, SplitNode},
    *,
};

fn size(cols: u16, rows: u16) -> Size {
    Size { cols, rows }
}
fn desktop() -> ArrangementIntention {
    let mut tree = SplitNode::Leaf(0);
    for row in 1..4 {
        assert!(tree.vsplit((row - 1) * 5, row * 5));
    }
    for row in 0..4 {
        for col in 1..5 {
            let id = row * 5 + col;
            assert!(tree.hsplit(id - 1, id));
        }
    }
    tree.equalize();
    ArrangementIntention::new(DesktopIntention::Tiled(tree))
}
fn overlay() -> FloatingEntry {
    FloatingEntry {
        id: 20,
        anchor: FloatingAnchor {
            horizontal: Anchor::Start(110),
            vertical: Anchor::End(12),
            width: 50,
            height: 14,
        },
    }
}
fn render(state: &ArrangementIntention, cols: u16, rows: u16) -> FrameProjection {
    project(
        state,
        size(cols, rows),
        ExclusiveZones::default(),
        7,
        DEFAULT_MIN_TILE,
    )
}
fn accounted(frame: &FrameProjection) -> Vec<WindowId> {
    let mut ids = frame.hidden.clone();
    for tile in &frame.tiles {
        ids.extend_from_slice(tile.ids());
    }
    ids.sort_unstable();
    ids
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, failure_persistence: None, ..ProptestConfig::default() })]
    #[test]
    fn resize_storm(sizes in prop::collection::vec((0u16..300,0u16..100),200),focus in 0u64..20) {
        let state = desktop();
        let initial = state.clone();
        let expected = (0..20).collect::<Vec<_>>();
        let mut last = None;
        for &(cols,rows) in &sizes {
            let frame = project(&state,size(cols,rows),ExclusiveZones::default(),focus,DEFAULT_MIN_TILE);
            prop_assert_eq!(accounted(&frame),expected.clone());
            let tiny = cols < 60 || rows < 16;
            prop_assert_eq!(frame.summary.size_class == SizeClass::Tiny,tiny);
            if tiny {
                prop_assert_eq!(frame.summary.tiny_hidden_count,frame.hidden.len());
                prop_assert_eq!(frame.tiles.len(),usize::from(cols>0 && rows>0));
                if let Some(t) = frame.tiles.first() {
                    prop_assert_eq!(t.ids(), &[focus]);
                    prop_assert_eq!(t.rect(),frame.work_area);
                }
            } else {
                prop_assert!(frame.hidden.is_empty());
                prop_assert_eq!(frame.summary.stacked_count,20-frame.tiles.len());
            }
            for tile in &frame.tiles {
                let r = tile.rect();
                prop_assert!(r.width>0 && r.height>0);
                prop_assert!(r.x+r.width<=cols && r.y+r.height<=rows);
                if !tiny { prop_assert!(r.width>=20 && r.height>=4); }
                if let ProjectedTile::Stack{active,tabs,..} = tile {
                    prop_assert!(tabs.contains(active));
                    if tabs.contains(&focus) { prop_assert_eq!(*active,focus); }
                }
            }
            last = Some(frame);
        }
        let (cols,rows) = sizes[199];
        prop_assert_eq!(last.unwrap(),project(&initial,size(cols,rows),ExclusiveZones::default(),focus,DEFAULT_MIN_TILE));
        prop_assert_eq!(initial,state);
    }
}

#[test]
fn round_trip_unfolds_and_restores_anchors() {
    let mut state = desktop();
    state.floating_overlay = Some(overlay());
    let wide = render(&state, 200, 60);
    assert_eq!(wide.tiles.len(), 21);
    assert_eq!(
        wide.tiles.last().unwrap().rect(),
        Rect::new(110, 34, 50, 14)
    );
    assert!(!wide.summary.clamped_floating);
    let compact = render(&state, 60, 20);
    assert!(compact.summary.stacked_count > 0);
    assert!(compact.summary.clamped_floating);
    assert_eq!(
        compact.tiles.last().unwrap().rect(),
        Rect::new(10, 0, 50, 14)
    );
    let again = render(&state, 200, 60);
    assert_eq!(wide, again);
    assert_eq!(
        format!("{wide:?}").as_bytes(),
        format!("{again:?}").as_bytes()
    );
}

#[test]
fn dock_does_not_change_class_or_ratios() {
    let state = desktop();
    let original = state.clone();
    for bottom in [0, 1, 0, 1] {
        let frame = project(
            &state,
            size(100, 16),
            ExclusiveZones {
                bottom,
                ..Default::default()
            },
            7,
            DEFAULT_MIN_TILE,
        );
        assert_eq!(frame.summary.size_class, SizeClass::Regular);
        assert_eq!(frame.work_area.height, 16 - bottom);
        assert_eq!(state, original);
    }
    for (cols, class) in [
        (59, SizeClass::Tiny),
        (60, SizeClass::Compact),
        (99, SizeClass::Compact),
        (159, SizeClass::Regular),
        (160, SizeClass::Wide),
    ] {
        assert_eq!(SizeClass::from_outer(size(cols, 16)), class);
        assert_eq!(SizeClass::from_outer(size(cols, 15)), SizeClass::Tiny);
    }
}

#[test]
fn recall_reconciles_membership_and_minimization() {
    let mut memory = ArrangementMemory::default();
    let wide = desktop();
    memory.save(SizeClass::Wide, &wide);
    let mut compact = wide.clone();
    let DesktopIntention::Tiled(tree) = &mut compact.desktop else {
        unreachable!()
    };
    assert!(tree.remove(2));
    assert!(tree.swap(3, 4));
    assert!(tree.split(5, 21, Axis::Vertical));
    assert!(compact.minimize(7));
    memory.save(SizeClass::Compact, &compact);
    let mut restored = memory.recall(SizeClass::Wide, &compact);
    assert_ne!(restored, compact);
    assert_eq!(restored, memory.recall(SizeClass::Wide, &compact));
    let mut expected: Vec<_> = (0..20)
        .filter(|id| *id != 2 && *id != 7)
        .chain([21])
        .collect();
    assert_eq!(accounted(&render(&restored, 200, 60)), expected);
    assert!(restored.restore(7));
    expected.push(7);
    expected.sort_unstable();
    assert_eq!(accounted(&render(&restored, 200, 60)), expected);
    memory.manual_size_lock = true;
    memory.save(SizeClass::Wide, &compact);
    assert_eq!(memory.recall(SizeClass::Wide, &compact), compact);
    memory.manual_size_lock = false;
    assert_eq!(memory.recall(SizeClass::Wide, &wide), wide);
}

#[test]
fn minimize_restores_exact_slots_and_zoom_ignores_minimized_focus() {
    let mut grid =
        ArrangementIntention::grid(GridSpec::preset("tiled", 3).unwrap(), &[1, 2, 7]).unwrap();
    grid.floating_overlay = Some(overlay());
    let mut floating = overlay();
    floating.id = 7;
    let floats = ArrangementIntention::new(DesktopIntention::Floating(vec![floating, overlay()]));
    for mut state in [desktop(), grid, floats] {
        let before = state.clone();
        let other = state.ids().into_iter().find(|&id| id != 7).unwrap();
        state.zoomed = Some(7);
        assert_eq!(render(&state, 200, 60).tiles.len(), 1);
        assert!(state.minimize(7));
        assert_eq!(state.zoomed, None);
        assert!(!accounted(&render(&state, 50, 15)).contains(&7));
        assert!(state.minimize(other));
        assert!(state.restore(7));
        assert!(state.restore(other));
        assert_eq!(state, before);
    }
}

#[test]
fn nearest_sibling_survives_and_empty_work_area_has_no_zero_rects() {
    let mut tree = SplitNode::Leaf(0);
    tree.hsplit(0, 2);
    tree.hsplit(0, 1);
    tree.hsplit(2, 3);
    let state = ArrangementIntention::new(DesktopIntention::Tiled(tree));
    let frame = project(
        &state,
        size(60, 20),
        Default::default(),
        0,
        DEFAULT_MIN_TILE,
    );
    assert_eq!(frame.tiles.len(), 2);
    assert_eq!(frame.tiles[0].ids(), &[0]);
    assert_eq!(frame.tiles[1].ids(), &[1, 2, 3]);
    let empty = project(
        &state,
        size(60, 20),
        ExclusiveZones {
            left: 60,
            ..Default::default()
        },
        0,
        DEFAULT_MIN_TILE,
    );
    assert!(empty.tiles.is_empty());
    assert_eq!(accounted(&empty), [0, 1, 2, 3]);
}

#[test]
fn wm_sources_are_pure() {
    fn scan(dir: &std::path::Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let compact: String = source.split_whitespace().collect();
            for name in ["ratatui", "vibe_tui_kit"] {
                assert!(!compact.contains(name), "{}: {name}", path.display());
            }
            for (root, names) in [
                ("std", &["io", "fs", "net", "process"][..]),
                ("crate", &["daemon", "ipc", "term"][..]),
            ] {
                for suffix in compact.split(&format!("{root}::")).skip(1) {
                    let imports = suffix.split(';').next().unwrap_or_default();
                    for item in imports.trim_start_matches('{').split(',') {
                        let name = item
                            .split(|c: char| !c.is_alphanumeric() && c != '_')
                            .next()
                            .unwrap_or_default();
                        assert!(!names.contains(&name), "{}: {root}::{name}", path.display());
                    }
                }
            }
        }
    }
    scan(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/wm"));
}

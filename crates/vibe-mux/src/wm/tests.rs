use super::{floating::*, grid::*, split::*, *};

#[test]
fn policies_split_grid_vmx1_and_floating() {
    let area = work_area(
        Rect::new(1, 2, 84, 27),
        ExclusiveZones {
            left: 1,
            right: 2,
            top: 2,
            bottom: 1,
        },
    );
    assert_eq!(area, Rect::new(2, 4, 81, 24));
    for mode in [DividerMode::Borderless, DividerMode::Tiled] {
        let mut tree = SplitNode::Leaf(10u32);
        assert!(tree.hsplit(10, 20));
        let encoded = serde_json::to_string(&tree).unwrap();
        assert_eq!(
            serde_json::from_str::<SplitNode<u32>>(&encoded).unwrap(),
            tree
        );
        let mut policy = TiledPolicy::new(tree, mode);
        let cells = policy.arrange(area).unwrap();
        let a = cells[0].rect;
        let b = cells[1].rect;
        assert_eq!(a.x + a.width + mode as u16, b.x);
        assert_eq!(b.x + b.width, 83);
        assert_eq!(
            policy.directional_focus(area, 10, Direction::Right),
            Some(20)
        );
        let g = policy.geometry(area).unwrap();
        let d = g.hit(42, 4).unwrap();
        policy.edit(|t| assert!(t.drag(d, 22, 4)));
        assert_eq!(policy.arrange(area).unwrap()[1].rect.x, 23);
        policy.edit(|t| t.equalize());
        assert_eq!(policy.arrange(area).unwrap(), cells);
        assert!(policy.toggle_zoom(10) && policy.toggle_zoom(20));
        assert_eq!(policy.arrange(area).unwrap()[0].rect, area);
        assert_eq!(policy.pop_zoom(), Some(20));
        assert_eq!(policy.arrange(area).unwrap()[0].id, 10);
        assert!(policy.toggle_zoom(10));
        policy.edit(|t| assert!(t.swap(10, 20) && t.remove(20)));
        assert_eq!(policy.tree(), &SplitNode::Leaf(10));
    }
    let size = Size { cols: 81, rows: 24 };
    for name in PRESETS {
        let spec = GridSpec::preset(name, 5).unwrap();
        assert!(spec.is_cuttable() && spec.tmux_layout(size).is_some());
    }
    let mut spec = GridSpec::preset("even-horizontal", 2).unwrap();
    assert_eq!(
        spec.tmux_layout(size).unwrap(),
        "00f6,81x24,0,0{40x24,0,0,0,40x24,41,0,1}"
    );
    spec.cols = 3;
    assert!(!spec.is_cuttable());
    spec.slots[0].col_span = 2;
    spec.slots[0].cwd = Some("/a b".into());
    spec.slots[0].start_cmd = Some("print 'λ'".into());
    spec.slots[0].color = Some("#abc".into());
    spec.slots[0].z_order = 5;
    assert!(spec.tmux_layout(size).is_none());
    let wire = spec.to_vmx1().unwrap();
    assert!(wire.starts_with("vmx1:"));
    assert_eq!(GridSpec::from_vmx1(&wire), Some(spec.clone()));
    let mut grid = GridPolicy::new(spec, &[7, 8]).unwrap();
    let cells = grid.arrange(area).unwrap();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[1].id, 7);
    assert_eq!(cells[1].rect, Rect::new(2, 4, 54, 24));
    grid.focused = Some(8);
    assert_eq!(grid.arrange(area).unwrap()[1].id, 8);
    grid.windows[0] = None;
    assert_eq!(grid.arrange(area).unwrap().len(), 1);
    grid.spec.slots = vec![
        GridSlot::new(0, 0, 2, 1),
        GridSlot::new(2, 0, 1, 2),
        GridSlot::new(1, 2, 2, 1),
        GridSlot::new(0, 1, 1, 2),
        GridSlot::new(1, 1, 1, 1),
    ];
    grid.spec.rows = 3;
    assert!(!grid.spec.is_cuttable()); // pinwheel: exact cover, no full cut

    let anchor = FloatingAnchor::nearest(Rect::new(63, 12, 20, 8), area);
    assert_eq!(anchor.horizontal, Anchor::End(0));
    assert_eq!(anchor.vertical, Anchor::Center(0));
    let floats = FloatingPolicy {
        windows: vec![(1, anchor)],
    };
    let tiny = Rect::new(3, 5, 8, 2);
    assert_eq!(floats.arrange(tiny).unwrap()[0].rect, tiny);
    assert_eq!(floats.windows[0].1, anchor);
    assert_eq!(
        floats.arrange(area).unwrap()[0].rect,
        Rect::new(63, 12, 20, 8)
    );
    let outside = FloatingAnchor::nearest(Rect::new(120, 100, 10, 5), area);
    assert_eq!(outside.resolve(area), Rect::new(73, 23, 10, 5));
    assert_eq!(SnapZone::at(area, 82, 27, 1), Some(SnapZone::BottomRight));
    assert_eq!(
        SnapZone::BottomRight.preview(area),
        Rect::new(42, 16, 41, 12)
    );
    assert_eq!(SnapZone::Left.preview(area), Rect::new(2, 4, 40, 24));
    assert_eq!(SnapZone::Full.preview(area), area);
}

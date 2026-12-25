//! Compatibility surface for the original one-cell, wide-coordinate layout.
pub use crate::wm::split::{
    Axis, Divider, Geometry, Layout, PaneId, Preset, SplitNode, WideRect as Rect,
};
#[cfg(test)]
use Axis::*;
#[cfg(test)]
mod tests {
    use super::*;
    const R: Rect = Rect {
        x: 2,
        y: 3,
        width: 101,
        height: 50,
    };
    #[test]
    fn presets() {
        for (p, n) in [
            (Preset::Focus, 1),
            (Preset::Pair(Horizontal), 2),
            (Preset::Pair(Vertical), 2),
            (Preset::Main, 4),
            (Preset::Grid2, 4),
            (Preset::Grid3, 9),
        ] {
            let t = SplitNode::preset(p, &(0..n).collect::<Vec<_>>()).unwrap();
            let g = t.geometry(R, (5, 3)).unwrap();
            assert_eq!(g.panes.len(), n as usize);
            assert_eq!(g.dividers.len() + 1, g.panes.len());
            let area = |r: Rect| r.width * r.height;
            assert_eq!(
                area(R),
                g.panes.iter().map(|p| area(p.1)).sum::<u32>()
                    + g.dividers.iter().map(|d| area(d.bounds)).sum::<u32>()
            );
            assert!(t.geometry(R, (102, 1)).is_none());
        }
    }
    #[test]
    fn drag_nested() {
        let mut t = SplitNode::Leaf(1);
        assert!(t.vsplit(1, 2));
        assert!(t.hsplit(2, 3));
        assert!(!t.hsplit(1, 3));
        let g = t.geometry(R, (10, 5)).unwrap();
        assert!(g.hit(2, 4).is_none());
        let d = g.hit(52, 50).unwrap();
        for (x, w) in [(0, 10), (200, 90)] {
            assert!(t.drag(d, x, 0));
            assert_eq!(t.geometry(R, (10, 5)).unwrap().panes[1].1.width, w)
        }
        assert!(t.swap(1, 3));
        assert!(t.remove(2));
        assert!(t.remove(1));
        assert_eq!(t, SplitNode::Leaf(3));
        assert!(!t.remove(3));
    }
    #[test]
    fn bounded_history() {
        let mut l = Layout::new(SplitNode::Leaf(1), 2);
        assert!(l.edit(|t| t.hsplit(1, 2)));
        l.toggle_zoom(2);
        assert_eq!(l.visible(), SplitNode::Leaf(2));
        l.toggle_zoom(2);
        assert!(l.undo() && l.undo() && !l.undo());
        assert!(l.redo());
        assert!(l.edit(|t| t.remove(2)));
        assert!(!l.redo() && !l.toggle_zoom(2));
    }
}

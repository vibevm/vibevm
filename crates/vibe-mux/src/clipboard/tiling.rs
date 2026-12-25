#![deny(unsafe_code)]
#[derive(Debug, PartialEq, Eq)]
pub struct Tile {
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub illegible: bool,
}
pub fn tile_count(w: u32, h: u32, edge: u32) -> u32 {
    if w == 0 || h == 0 || edge == 0 {
        0
    } else if h <= w.saturating_mul(3) || h <= edge {
        1
    } else {
        1 + (h - edge).div_ceil(edge.saturating_sub(100).max(1))
    }
}
pub fn tiles(w: u32, h: u32, edge: u32) -> impl Iterator<Item = Tile> {
    let n = tile_count(w, h, edge);
    (0..n).map(move |i| {
        let y = i * edge.saturating_sub(100).max(1);
        Tile {
            y,
            width: w,
            height: if n == 1 { h } else { edge.min(h - y) },
            illegible: w < 700,
        }
    })
}
#[test]
fn coverage() {
    for h in [1, 2000, 2001, 3900, 3901, 8000, u32::MAX] {
        let t = tiles(600, h, 2000).last().unwrap();
        assert_eq!(t.y + t.height, h);
        assert!(t.illegible)
    }
    assert_eq!(tile_count(700, 2100, 2000), 1);
    assert_eq!(tile_count(1, 3901, 2000), 3);
    assert_eq!(tile_count(0, 10, 1), 0);
}

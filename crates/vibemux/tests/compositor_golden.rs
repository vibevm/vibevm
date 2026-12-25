use ratatui_core::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier},
};
use std::time::{Duration, Instant};
use vibe_mux::{
    term::Terminal,
    wm::{self, WindowPlacement},
};
use vibe_tui_kit::theme::UiTier::{T0, T3};
use vibemux::compositor::{CompositorLayer::*, *};

fn pane(w: u16, h: u16, s: &str) -> Buffer {
    let mut c = Cell::default();
    c.set_symbol(s)
        .set_fg(Color::Rgb(224, 222, 244))
        .set_bg(Color::Rgb(38, 35, 58));
    Buffer::filled(Rect::new(0, 0, w, h), c)
}
fn window(cells: &Buffer, rect: wm::Rect, z: i32) -> WindowSurface<'_> {
    WindowSurface {
        placement: WindowPlacement {
            id: z as u64,
            rect,
            z_order: z,
            floating: true,
            minimized: false,
        },
        cells,
        active: true,
        size_owner: true,
        fixed_size: false,
    }
}
fn layer(layer: CompositorLayer, x: u16, text: &str) -> LayerSurface {
    let rect = Rect::new(x, 1, text.len() as u16, 1);
    let mut cells = pane(rect.width, 1, " ");
    for (cell, c) in cells.content.iter_mut().zip(text.chars()) {
        cell.set_char(c).set_bg(Color::Rgb(64, 61, 82));
    }
    LayerSurface {
        id: x.into(),
        layer,
        rect,
        exclusive_zone: Default::default(),
        cells,
        opacity_dim: false,
    }
}
fn rows(frame: &Buffer) -> Vec<String> {
    frame
        .content
        .chunks(frame.area.width as usize)
        .map(|row| row.iter().map(Cell::symbol).collect())
        .collect()
}
#[test]
fn stack_golden() {
    let a = pane(12, 4, "a");
    let b = pane(4, 1, "B");
    let mut rear = window(&a, wm::Rect::new(1, 1, 12, 4), 1);
    rear.active = false;
    let mut front = window(&b, wm::Rect::new(4, 2, 8, 3), 2);
    front.size_owner = false;
    let layers = [
        layer(Overlay, 9, "HUD"),
        layer(Top, 6, "TOP----"),
        layer(Bottom, 3, "BOT-------"),
        layer(Background, 0, ".............."),
    ];
    for tier in [T3, T0] {
        let c = Compositor::new(tier);
        let f = c.compose(16, 7, &[front, rear], &layers);
        assert_eq!(
            rows(&f),
            [
                "                ",
                ".aaBOTTOPHUD-.  ",
                " aaa        a   ",
                " aaa  BBBB  a   ",
                " aaa        a   ",
                "                ",
                "                "
            ]
        );
        assert!(f[(1, 2)].modifier.contains(Modifier::DIM));
        assert!(!f[(6, 3)].modifier.contains(Modifier::DIM));
        let mut fixed = front;
        fixed.size_owner = true;
        fixed.fixed_size = true;
        assert_eq!(f, c.compose(16, 7, &[rear, fixed], &layers));
        let ansi = String::from_utf8(encode_frame(None, &f, tier)).unwrap();
        if tier == T3 {
            assert_eq!(f[(0, 0)].bg, Color::Rgb(25, 23, 36));
            assert_eq!(f[(3, 5)].bg, Color::Rgb(16, 15, 24));
            assert_eq!(f[(3, 6)].bg, Color::Rgb(18, 17, 27));
            assert!(ansi.contains("38;2;110;106;134;48;2;25;23;36m"));
        } else {
            assert!(
                f.content
                    .iter()
                    .all(|c| c.fg == Color::Reset && c.bg == Color::Reset)
            );
            assert!(!ansi.contains("38;") && !ansi.contains("48;"));
            assert_eq!(
                encode_frame(None, &a, T0),
                encode_frame(
                    None,
                    &c.compose(12, 4, &[window(&a, wm::Rect::new(0, 0, 12, 4), 0)], &[]),
                    T0
                )
            );
        }
        if let Some(dir) = std::env::var_os("VIBEMUX_GOLDEN_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("compositor-{tier:?}.ansi")),
                ansi,
            )
            .unwrap();
        }
    }
}
#[test]
fn previews_only_borrow_visible_cells() {
    let mut terminal = Terminal::new(8, 4, 0);
    terminal.feed(b"abcdefgh\r\n12345678\r\nijklmnop");
    let grid = terminal.grid();
    let full = thumbnail_surface(grid, 8, 4);
    let tiny = thumbnail_surface(grid, 4, 2);
    assert_eq!(rows(&tiny), ["aceg", "ikmo"]);
    assert_eq!(tiny, thumbnail_surface(&full, 4, 2));
    assert_eq!(terminal.grid().dimensions(), (8, 4));
    assert_eq!(full, thumbnail_surface(terminal.grid(), 8, 4));
}
#[test]
fn ease_out_and_instant_motion() {
    let a = AnimationState::new(T3, false);
    assert_eq!(a.duration_ms(), 150);
    assert_eq!(
        [0, 75, 150, 151].map(|t| a.progress(t)),
        [0., 0.875, 1., 1.]
    );
    for a in [
        AnimationState::new(T0, false),
        AnimationState::new(T3, true),
    ] {
        assert_eq!(a.duration_ms(), 0);
        assert_eq!(a.progress(0), 1.);
    }
}
#[test]
fn dirty_spans_only() {
    let old = pane(8, 3, ".");
    let mut new = old.clone();
    new[(1, 1)].set_char('A');
    new[(2, 1)].set_char('B');
    new[(5, 1)].set_char('C');
    assert_eq!(
        encode_frame(Some(&old), &new, T0),
        b"\x1b[?2026h\x1b[2;2H\x1b[0mAB\x1b[2;6HC\x1b[0m\x1b[?2026l"
    );
    assert_eq!(
        encode_frame(Some(&new), &new, T3),
        b"\x1b[?2026h\x1b[?2026l"
    );
}
#[test]
fn drag_p95() {
    let buffer = pane(64, 20, "x");
    let mut windows: Vec<_> = (0..8)
        .map(|n| window(&buffer, wm::Rect::new(n * 10, n * 3, 64, 20), n.into()))
        .collect();
    for w in &mut windows[..7] {
        w.active = false;
    }
    let c = Compositor::new(T3);
    let mut samples = Vec::with_capacity(200);
    for i in 0..200 {
        let x = i % 96;
        windows[7].placement.rect.x = x;
        let start = Instant::now();
        let f = std::hint::black_box(c.compose(160, 48, &windows, &[]));
        samples.push(start.elapsed());
        assert_eq!(f[(x + 63, 40)], buffer[(63, 19)]);
    }
    samples.sort_unstable();
    eprintln!("drag p95: {:?}", samples[189]);
    assert!(samples[189] < Duration::from_millis(16));
}

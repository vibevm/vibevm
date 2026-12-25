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
use vibe_tui_kit::theme::{
    UiTier::{T0, T3},
    palette::*,
};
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
            if tier == T3 {
                [
                    "·          ·    ",
                    ".aaBOTTOPHUD-.  ",
                    " aaa        a   ",
                    " aaa  BBBB  a   ",
                    " aaa        a · ",
                    " ·          ·   ",
                    "          ·     ",
                ]
            } else {
                [
                    "                ",
                    ".aaBOTTOPHUD-.  ",
                    " aaa        a   ",
                    " aaa  BBBB  a   ",
                    " aaa        a   ",
                    "                ",
                    "                ",
                ]
            }
        );
        assert_eq!(f[(1, 2)].modifier.contains(Modifier::DIM), tier == T0);
        assert!(!f[(6, 3)].modifier.contains(Modifier::DIM));
        let mut fixed = front;
        fixed.size_owner = true;
        fixed.fixed_size = true;
        assert_eq!(f, c.compose(16, 7, &[rear, fixed], &layers));
        let ansi = String::from_utf8(encode_frame(None, &f, tier)).unwrap();
        if tier == T3 {
            assert_eq!(f[(0, 0)].bg, Color::Rgb(21, 20, 27));
            assert_eq!(f[(3, 5)].bg, Color::Rgb(13, 12, 17));
            assert_eq!(f[(3, 6)].bg, Color::Rgb(21, 20, 27));
            assert!(ansi.contains("38;2;62;51;90;48;2;21;20;27m"));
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
fn crossing_shadows_and_scrim() {
    let a = pane(5, 5, "x");
    let windows = [
        window(&a, wm::Rect::new(1, 3, 5, 5), 1),
        window(&a, wm::Rect::new(4, 1, 5, 5), 2),
    ];
    let c = Compositor::new(T3);
    let f = c.compose(12, 10, &windows, &[]);
    assert_eq!(f[(6, 6)].bg, Color::Rgb(13, 12, 17));
    assert_eq!(f[(6, 6)].fg, Color::Rgb(69, 55, 104));
    assert_eq!(f[(5, 6)].bg, Color::Rgb(24, 22, 36));
    assert_eq!(f[(6, 5)], a[(0, 0)]);
    assert_eq!(f[(9, 1)].bg, BG);
    assert_eq!(f[(1, 8)].bg, BG);
    let mut top = layer(Top, 6, "T");
    top.rect.y = 6;
    let mut hud = layer(Overlay, 7, "H");
    hud.rect.y = 6;
    let f = c.compose(12, 10, &windows, &[top.clone(), hud.clone()]);
    assert_eq!(f[(6, 6)], top.cells[(0, 0)]);
    assert_eq!(f[(7, 6)], hud.cells[(0, 0)]);
    hud.opacity_dim = true;
    let f = c.compose(12, 10, &windows, &[top, hud.clone()]);
    assert_eq!(f[(6, 6)].fg, Color::Rgb(120, 117, 139));
    assert_eq!(f[(6, 6)].bg, Color::Rgb(49, 47, 63));
    assert_eq!(f[(7, 6)], hud.cells[(0, 0)]);
}

fn desktop_window(
    tier: vibe_tui_kit::theme::UiTier,
    size: (u16, u16),
    active: bool,
    title: &str,
    path: &str,
    body: &str,
) -> Buffer {
    let mut b = pane(size.0, size.1, " ");
    for cell in &mut b.content {
        cell.set_bg(PANEL);
    }
    vibe_tui_kit::widgets::WindowFrame {
        tier,
        active,
        title,
        lock_badge: None,
    }
    .render_with_hits(b.area, &mut b);
    // Mockup 01 reserves an extra cell before the controls.
    b.content[1..size.0 as usize - 1].rotate_right(1);
    if tier == T3 {
        for (x, color) in [(2, RED), (4, AMBER), (6, GREEN)] {
            b[(x, 0)].set_fg(if active { color } else { FAINT });
        }
    }
    b.set_string(9 + title.chars().count() as u16, 0, path, DIM);
    for (i, line) in body.lines().enumerate() {
        b.set_string(3, 2 + i as u16, line, if i == 0 { TEAL } else { TXT });
    }
    b
}
fn strip(kind: CompositorLayer, x: u16, y: u16, text: &str, fg: Color, bg: Color) -> LayerSurface {
    let mut s = layer(kind, x, " ");
    s.rect = Rect::new(x, y, text.chars().count() as u16, 1);
    s.cells = pane(s.rect.width, 1, " ");
    s.cells.set_string(
        0,
        0,
        text,
        ratatui_core::style::Style::default().fg(fg).bg(bg),
    );
    s
}
#[test]
fn mockup14_120x36() {
    let bar = format!(
        "{:<94}{:>26}",
        " ≡ Ctrl+B — меню    ◱ Плавающий стол    ○ Стол 1 editor ●    ◉ Стол 2 app !    +",
        "app · 2 клиента · 14:32  "
    );
    let dock = "▐ Свёрнутые  ▸ npm run dev  ●   ◆ psql prod   ≡ htop  ▌";
    let mut pill = strip(
        Top,
        (120 - dock.chars().count() as u16) / 2,
        35,
        dock,
        FAINT,
        CARD,
    );
    for (i, ch) in dock.chars().enumerate() {
        let c = &mut pill.cells[(i as u16, 0)];
        match ch {
            '▐' | '▌' => {
                c.set_fg(CARD).set_bg(BG);
            }
            '●' => {
                c.set_fg(AMBER).set_bg(CARD2);
            }
            _ if matches!(i,12..=29 | 31..=43 | 45..=52) => {
                c.set_fg(TXT).set_bg(CARD2);
            }
            _ => {}
        }
    }
    let layers = [
        strip(Top, 0, 0, &bar, DIM, BAR),
        pill,
        strip(
            Top,
            68,
            31,
            " Правая половина · отпустите — встанет сюда ",
            BG,
            ACC,
        ),
    ];
    for tier in [T3, T0] {
        let a = desktop_window(
            tier,
            (58, 20),
            false,
            "◆ nvim",
            "~/src/app/main.rs",
            "fn main() {\n    run();\n}",
        );
        let mut b = desktop_window(
            tier,
            (50, 12),
            false,
            "≡ tail -f",
            "logs/api.log",
            "INFO  request completed: status=200 clean\nINFO  running tests",
        );
        b.set_string(47, 0, "●", AMBER);
        let d = desktop_window(
            tier,
            (46, 15),
            true,
            "▸ cargo test",
            "~/src/app",
            "$ cargo test\n\n  Running tests\n  layout ... ok\n  render ... ok\n  input  ... ok\n\n  3 passed",
        );
        let mut windows = [
            window(&a, wm::Rect::new(3, 3, 58, 20), 1),
            window(&b, wm::Rect::new(24, 17, 50, 12), 2),
            window(&d, wm::Rect::new(78, 8, 46, 15), 3),
        ];
        windows[0].active = false;
        windows[1].active = false;
        let f = Compositor::new(tier).compose_with_snap(
            120,
            36,
            &windows,
            &layers,
            Some((Rect::new(61, 2, 58, 32), 3)),
        );
        let lines = rows(&f);
        assert!(lines[31].contains("Правая половина"));
        assert!(lines[35].contains(dock));
        assert!(lines[19].contains("status=200 clean"));
        for y in 17..29 {
            assert_eq!(f[(61, y)].symbol(), b[(37, y - 17)].symbol());
        }
        assert_eq!(f[(61, 2)].symbol(), "┆");
        assert_eq!(f[(78, 8)], d[(0, 0)]);
        let ansi = encode_frame(None, &f, tier);
        if tier == T3 {
            let text = std::str::from_utf8(&ansi).unwrap();
            for row in 1..=36 {
                let cup = format!("\x1b[{row};1H");
                let start = text.split_once(&cup).unwrap().1;
                assert!(start.starts_with("\x1b[0;"), "row {row}");
                if row > 1 {
                    assert!(start.split_once('m').unwrap().0.ends_with(";48;2;21;20;27"));
                }
            }
            for y in 1..36 {
                for x in 0..=10 {
                    if x < 3 || !(3..23).contains(&y) && !(y == 23 && x >= 4) {
                        assert_eq!(f[(x, y)].bg, BG, "{x},{y}");
                    }
                }
            }
            assert_eq!(f[(0, 0)].bg, BAR);
            assert_eq!(f[(5, 3)].fg, FAINT);
            assert_eq!(f[(6, 5)].fg, Color::Rgb(102, 163, 158));
            assert_eq!(f[(80, 8)].fg, RED);
            assert_eq!(f[(9, 1)].symbol(), "·");
            assert_eq!(f[(4, 23)].bg, Color::Rgb(13, 12, 17));
            assert_eq!(f[(64, 4)].bg, Color::Rgb(46, 39, 66));
            assert_eq!(f[(62, 19)].bg, Color::Rgb(51, 43, 72));
            assert_eq!(f[(61, 19)].bg, Color::Rgb(109, 87, 154));
        } else {
            assert_eq!(f[(78, 8)].symbol(), "┏");
            assert_eq!(f[(3, 3)].symbol(), "┌");
            assert!(f[(88, 8)].modifier.contains(Modifier::BOLD));
            assert!(!f[(13, 3)].modifier.contains(Modifier::BOLD));
            assert_eq!(f[(9, 1)].symbol(), " ");
            assert!(
                f.content
                    .iter()
                    .all(|c| c.fg == Color::Reset && c.bg == Color::Reset)
            );
            assert_eq!(f[(4, 23)], Cell::default());
        }
        if let Some(dir) = std::env::var_os("VIBEMUX_GOLDEN_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("mockup14-120x36-{tier:?}.ansi")),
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

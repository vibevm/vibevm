use ratatui_core::{
    buffer::Buffer,
    layout::Rect as Area,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Widget,
};
use std::time::{Duration, Instant};
use vibe_mux::{
    protocol::{SessionId, WindowId},
    wm::{Rect, work_area},
};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::{mix_color, palette::*},
    widgets::WindowFrame,
};
use vibemux::{
    compositor::{Compositor, CompositorLayer, LayerSurface, encode_frame},
    input::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers},
    shell::nav::{
        desktops::{AllDesktops, Desktop, Session, View},
        switcher::Switcher,
        windows::{AllWindows, Info, NavIntent, WindowCard},
    },
};
fn key(k: K) -> KeyEvent {
    KeyEvent::new(k, KeyModifiers::NONE)
}
fn text(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
fn cards(b: &Buffer) -> Vec<WindowCard<'_>> {
    ["editor", "git status", "build", "logs", "notes", "shell"]
        .into_iter()
        .enumerate()
        .map(|(i, title)| WindowCard {
            id: WindowId(i as u64),
            title,
            minimized: i == 1,
            snapshot: b,
        })
        .collect()
}
fn views() -> impl Iterator<Item = View> {
    [(120, 36), (80, 24)]
        .into_iter()
        .flat_map(|(width, height)| {
            [UiLang::En, UiLang::Ru].into_iter().flat_map(move |lang| {
                [UiTier::T3, UiTier::T0].into_iter().map(move |tier| View {
                    width,
                    height,
                    lang,
                    tier,
                })
            })
        })
}
#[test]
fn frames_and_layout() {
    for v in views() {
        let View {
            width,
            height,
            lang,
            tier,
        } = v;
        let compositor = Compositor::new(tier);
        let mut scene = Compositor::new(UiTier::T3).compose(width, height, &[], &[]);
        for y in (0..height).step_by(3) {
            let mut r = scene.area;
            r.y = y;
            r.height = 1;
            Line::styled("  $ cargo test             running tests             12 passed             finished",UiTokens::rose_pine().search).render(r,&mut scene);
        }
        let frozen = scene.clone();
        let items = cards(&scene);
        let desks = ["dev", "ops", "docs"].map(|title| Desktop {
            title,
            snapshot: &scene,
            windows: &items,
        });
        let sessions = [(1, "workspace"), (2, "sandbox")].map(|(id, name)| Session {
            id: SessionId(id),
            name,
            desktops: &desks,
        });
        let all = AllDesktops::default();
        assert!(!text(&all.render(v, &sessions[..1]).cells).contains("workspace"));
        let desktops = all.render(v, &sessions);
        let d = text(&desktops.cells);
        for label in ["workspace", "sandbox", "dev", "editor", "+"] {
            assert!(d.contains(label));
        }
        let windows = AllWindows::default().render(v, &items);
        assert!(text(&windows.cells).contains(lang.tr("[Dock]", "[Док]")));
        assert!(
            windows
                .cells
                .content
                .iter()
                .any(|c| c.symbol() == lang.tr("a", "а")
                    && c.modifier.contains(Modifier::BOLD)
                    && (tier == UiTier::T0 || (c.fg, c.bg) == (BG, ACC)))
        );
        let switcher = Switcher::new(&items, false).render(v, &scene);
        assert!(text(&switcher.cells).contains(lang.tr("[Restore]", "[Восстановить]")));
        assert!(switcher.opacity_dim);
        let outer = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let mut resizes = 0;
        for (title, layer) in [
            (lang.tr("All desktops", "Все столы"), desktops),
            (lang.tr("All windows", "Все окна"), windows),
            (lang.tr("Switcher", "Переключатель"), switcher),
        ] {
            assert_eq!(layer.layer, CompositorLayer::Overlay);
            assert_eq!(layer.exclusive_zone, Default::default());
            let area = work_area(outer, layer.exclusive_zone);
            resizes += usize::from((area.width, area.height) != (width, height));
            assert!(text(&layer.cells).contains(title));
            if tier == UiTier::T0 {
                for c in &layer.cells.content {
                    for color in [c.fg, c.bg, c.underline_color] {
                        assert!(!matches!(color, Color::Rgb(..)));
                    }
                }
            }
            let frame = compositor.compose(width, height, &[], &[layer]);
            let ansi = encode_frame(None, &frame, tier);
            if tier == UiTier::T0 {
                let output = String::from_utf8(ansi).unwrap();
                assert!(!output.contains("38;2;") && !output.contains("48;2;"));
            }
        }
        assert_eq!(resizes, 0);
        assert_eq!(scene, frozen);
    }
}
#[test]
fn keyboard_intents() {
    for v in views() {
        let b = Buffer::empty(Default::default());
        let items = cards(&b);
        let restore = Some(NavIntent::Activate {
            window: WindowId(1),
            restore: true,
        });
        let mut windows = AllWindows::default();
        assert_eq!(windows.key(v, &items, key(K::Char('s'))), restore);
        for c in "/GIT".chars() {
            assert_eq!(windows.key(v, &items, key(K::Char(c))), None);
        }
        assert!(!text(&windows.render(v, &items).cells).contains("editor"));
        assert_eq!(windows.key(v, &items, key(K::Enter)), restore);
        let mut switcher = Switcher::new(&items, true);
        switcher.key(key(K::Tab));
        switcher.key(KeyEvent::new(K::Tab, KeyModifiers::SHIFT));
        assert_eq!(switcher.key(key(K::Enter)), restore);
        let mut release = key(K::Tab);
        release.kind = KeyEventKind::Release;
        assert_eq!(switcher.key(release), restore);
        assert_eq!(Switcher::new(&items, false).key(release), None);
        let desks = [Desktop {
            title: "dev",
            windows: &items,
            snapshot: &b,
        }];
        let sessions = [Session {
            id: SessionId(1),
            name: "local",
            desktops: &desks,
        }];
        let mut d = AllDesktops::default();
        d.key(v, &sessions, key(K::Down));
        d.key(v, &sessions, key(K::Right));
        assert_eq!(d.key(v, &sessions, key(K::Enter)), restore);
        d.key(v, &sessions, key(K::Up));
        d.key(v, &sessions, key(K::Right));
        assert_eq!(
            d.key(v, &sessions, key(K::Enter)),
            Some(NavIntent::NewDesktop(SessionId(1)))
        );
    }
}
#[test]
fn fifty_windows() {
    for v in views() {
        let snapshot = Compositor::new(v.tier).compose(v.width, v.height, &[], &[]);
        let start = Instant::now();
        let items: Vec<_> = (0..50)
            .map(|id| WindowCard {
                id: WindowId(id),
                title: "term",
                minimized: false,
                snapshot: &snapshot,
            })
            .collect();
        let mut overview = AllWindows::default();
        let layer = overview.render(v, &items);
        assert!(start.elapsed() < Duration::from_millis(100));
        assert!(text(&layer.cells).contains("1/50"));
        overview.key(v, &items, key(K::PageDown));
        assert_eq!(
            overview.key(v, &items, key(K::Char('a'))),
            Some(NavIntent::Activate {
                window: WindowId(if v.width == 120 { 16 } else { 6 }),
                restore: false
            })
        );
    }
}

// Coloured terminal transcripts from the design samples, before any overlay rendering.
#[rustfmt::skip]
const TRANSCRIPTS: &[&[&[(&str,Color)]]] = &[
 &[
    &[("use ", PINK), ("std::net::TcpListener;", TXT)], &[("", TXT)],
    &[("pub fn ", PINK), ("main", BLUE), ("() -> ", TXT), ("Result", TEAL), ("<()> {", TXT)],
    &[("    let ", PINK), ("cfg = ", TXT), ("Config", TEAL), ("::load(", TXT), ("\"app.toml\"", GREEN), (")?;", TXT)],
    &[("    let ", PINK), ("listener = ", TXT), ("TcpListener", TEAL), ("::bind(cfg.addr)?;", TXT)],
    &[("    ", TXT), ("// accept loop, one task per client", DIM)],
    &[("    for ", PINK), ("stream ", TXT), ("in ", PINK), ("listener.incoming() {", TXT)],
    &[("        ", TXT), ("spawn", BLUE), ("(handle(stream?));", TXT)], &[("    }", TXT)], &[("    ", TXT), ("Ok", TEAL), ("(())", TXT)],
    &[("}", TXT)], &[("", TXT)],
    &[("fn ", PINK), ("handle", BLUE), ("(s: ", TXT), ("TcpStream", TEAL), (") -> ", TXT), ("Task", TEAL), (" {", TXT)],
    &[("    ", TXT), ("Task", TEAL), ("::new(", TXT), ("async move ", PINK), ("{", TXT)],
    &[("        let ", PINK), ("req = ", TXT), ("read_request", BLUE), ("(&s).await?;", TXT)],
    &[("        ", TXT), ("route", BLUE), ("(req).await", TXT)], &[("    })", TXT)], &[("}", TXT)],
 ],
 &[
    &[("$ ", DIM), ("cargo test", TXT)], &[("   Compiling ", GREEN), ("app v0.4.0", TXT)],
    &[("    Finished ", GREEN), ("test profile in 6.12s", TXT)], &[("running 124 tests", TXT)],
    &[("test api::login ... ", TXT), ("ok", GREEN)], &[("test api::logout ... ", TXT), ("ok", GREEN)],
    &[("test db::pool ... ", TXT), ("ok", GREEN)], &[("test db::retry ... ", TXT), ("FAILED", RED)],
    &[("test router::match ... ", TXT), ("ok", GREEN)], &[("", TXT)], &[("failures: db::retry", RED)],
    &[("test result: ", TXT), ("FAILED", RED), (". 123 passed; 1 failed", TXT)],
 ],
 &[
    &[("14:32:01 ", DIM), ("GET  ", BLUE), ("/health      ", TXT), ("200", GREEN)],
    &[("14:32:02 ", DIM), ("GET  ", BLUE), ("/users       ", TXT), ("200", GREEN)],
    &[("14:32:04 ", DIM), ("POST ", AMBER), ("/login       ", TXT), ("401", RED)],
    &[("14:32:04 ", DIM), ("POST ", AMBER), ("/login       ", TXT), ("200", GREEN)],
    &[("14:32:07 ", DIM), ("GET  ", BLUE), ("/orders?p=2  ", TXT), ("200", GREEN)],
    &[("14:32:09 ", DIM), ("GET  ", BLUE), ("/orders?p=3  ", TXT), ("200", GREEN)],
    &[("14:32:11 ", DIM), ("PUT  ", AMBER), ("/orders/77   ", TXT), ("204", GREEN)],
    &[("14:32:15 ", DIM), ("GET  ", BLUE), ("/health      ", TXT), ("200", GREEN)],
 ],
 &[
    &[("[Running ", DIM), ("'cargo check'", TXT), ("]", DIM)], &[("    Checking ", GREEN), ("app v0.4.0", TXT)],
    &[("    Finished ", GREEN), ("dev in 1.9s", TXT)], &[("[Finished running. Exit status: 0]", DIM)],
 ],
 &[
    &[("test bench_route ... ", TXT), ("bench: 812 ns/iter", TEAL)], &[("test bench_pool  ... ", TXT), ("panicked", RED)],
    &[("error: bench failed", RED)], &[("", TXT)], &[("↻ Перезапустить   ✕ Убрать", ACC)],
 ],
 &[
    &[("~/src/app ", TEAL), ("main ", PINK), ("❯ ", ACC), ("git status -s", TXT)], &[(" M src/router.rs", AMBER)],
    &[(" M src/main.rs", AMBER)], &[("~/src/app ", TEAL), ("main ", PINK), ("❯ ", ACC)],
 ],
];

fn transcript(l: UiLang, i: usize, start: usize, n: usize) -> Buffer {
    let mut b = Buffer::empty(Area::new(0, 0, 64, n as u16));
    for (y, line) in TRANSCRIPTS[i].iter().skip(start).take(n).enumerate() {
        let mut x = 0;
        for &(s, col) in *line {
            let s = if i == 4 && y + start == 4 {
                l.tr("↻ Restart   ✕ Dismiss", s)
            } else {
                s
            };
            b.set_string(x, y as u16, s, Style::default().fg(col));
            x += s.chars().count() as u16;
        }
    }
    b
}
fn live(v: View) -> LayerSurface {
    let l = v.lang;
    let rect = Area::new(0, 0, v.width, v.height);
    let mut b = Buffer::empty(rect);
    b.set_style(rect, Style::default().fg(TXT).bg(PANEL));
    b.set_style(
        Area::new(0, 0, v.width, 1),
        Style::default().fg(TXT).bg(BAR),
    );
    #[rustfmt::skip]
    let bar = [
        (1,"≡",ACC,true),(3,l.tr("Ctrl+B — menu", "Ctrl+B — меню"),DIM,false), (38,"◉",ACC,false),(40,"1 editor",TXT,true),
        (51,"○ 2 tests",DIM,false),(61,"●",AMBER,false),(65,"○ 3 logs",DIM,false),
        (76,"○ 4 notes",DIM,false),(86,"!",RED,true),(90,"+",DIM,false),(96,l.tr("app · 2 clients · 14:32", "app · 2 клиента · 14:32"),DIM,false),
    ];
    for (x, s, col, bold) in bar {
        if x < v.width {
            let st = Style::default().fg(col);
            b.set_string(
                x,
                0,
                s,
                if bold {
                    st.add_modifier(Modifier::BOLD)
                } else {
                    st
                },
            );
        }
    }
    let split = v.width * 3 / 5;
    let half = v.height / 2;
    #[rustfmt::skip]
    let panes=[
        (Area::new(0,1,split,v.height-1),"◆ nvim ~/src/app/main.rs",None),
        (Area::new(split,1,v.width-split,half),"▸ cargo test ~/src/app",Some("✕ 1")),
        (Area::new(split,1+half,v.width-split,v.height-half-1),"≡ tail -f logs/api.log",Some("●")),
    ];
    for (i, (a, title, badge)) in panes.into_iter().enumerate() {
        WindowFrame {
            tier: v.tier,
            active: i == 0,
            title,
            lock_badge: badge,
        }
        .render(a, &mut b);
        let title_start = a.x + 8;
        let path = title_start + [7, 13, 10][i];
        if i == 0 {
            b.set_style(a, Style::default().remove_modifier(Modifier::BOLD));
        }
        b.set_style(
            Area::new(title_start, a.y, path - title_start, 1),
            if i == 0 {
                Style::default().fg(ACC).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(DIM)
            },
        );
        b.set_style(
            Area::new(
                path,
                a.y,
                title_start + title.chars().count() as u16 + 1 - path,
                1,
            ),
            Style::default().fg(if i == 0 { DIM } else { FAINT }),
        );
        if let Some(mark) = badge {
            b.set_string(
                a.right() - 3 - mark.chars().count() as u16,
                a.y,
                format!(" {mark} "),
                Style::default()
                    .fg(if i == 1 { RED } else { AMBER })
                    .add_modifier(Modifier::BOLD),
            );
        }
        let src = transcript(l, i, 0, a.height as usize - 2);
        for y in 0..a.height - 2 {
            for x in 0..(a.width - 4).min(64) {
                let c = &src[(x, y)];
                if c.fg != Color::Reset {
                    b[(a.x + 2 + x, a.y + 1 + y)]
                        .set_symbol(c.symbol())
                        .set_fg(if i == 0 {
                            c.fg
                        } else {
                            mix_color(c.fg, PANEL, 0.25)
                        });
                }
            }
        }
    }
    LayerSurface {
        id: 1,
        layer: CompositorLayer::Top,
        rect,
        exclusive_zone: Default::default(),
        cells: b,
        opacity_dim: false,
    }
}
fn miniature(i: usize) -> Buffer {
    let w = if i == 3 { 18 } else { 23 };
    let mut b = Buffer::empty(Area::new(0, 0, w * 3, 24));
    let mut pane = |x: u16, y: u16, width: u16, h: u16, col| {
        for j in y..y + h {
            for k in x..x + width {
                let row = j + 5;
                let ink = ((k + 4 + i as u16 * 29) * 7 + row * 3) % 9 < 4
                    && k + 2 * (row % 3) < x + width;
                b[(3 * k, 3 * j)]
                    .set_symbol(if ink { "x" } else { " " })
                    .set_fg(col);
            }
        }
    };
    match i {
        0 => {
            pane(0, 0, 12, 8, BLUE);
            pane(13, 0, 10, 4, GREEN);
            pane(13, 5, 10, 3, AMBER);
            for y in 0..8 {
                b[(36, y * 3)].set_symbol("│");
            }
            for x in 13..23 {
                b[(x * 3, 12)].set_symbol("─");
            }
        }
        1 => {
            for (x, c) in [(0, GREEN), (7, TEAL), (14, RED)] {
                pane(x, 0, 6, 8, c);
            }
            for x in [6, 13] {
                for y in 0..8 {
                    b[(x * 3, y * 3)].set_symbol("│");
                }
            }
        }
        2 => pane(0, 0, w, 8, AMBER),
        _ => {
            pane(0, 0, w, 4, PINK);
            pane(0, 5, w, 3, BLUE);
            for x in 0..w {
                b[(x * 3, 12)].set_symbol("─");
            }
        }
    }
    b
}
#[test]
fn replay() {
    for v in views() {
        let l = v.lang;
        let transcript = |i, start, n| transcript(l, i, start, n);
        let sources = [
            transcript(0, 2, 9),
            transcript(1, 3, 9),
            transcript(2, 0, 8),
            transcript(5, 0, 4),
            Buffer::empty(Area::default()),
            transcript(3, 0, 4),
            transcript(4, 0, 5),
        ];
        let titles = [
            "nvim",
            "cargo test",
            "tail -f",
            "zsh",
            "notes.md",
            "cargo watch",
            "bench",
        ];
        let cards: [_; 7] = std::array::from_fn(|i| WindowCard {
            id: WindowId(i as u64),
            title: titles[i],
            minimized: false,
            snapshot: &sources[i],
        });
        let names = ["editor", "tests", "logs", "notes"];
        let info = |id: WindowId| {
            let i = id.0 as usize;
            let num = [1, 2, 3, 1, 4, 2, 2][i];
            Info {
                icon: ["◆", "▸", "≡", "$", "✎", "▸", "✕"][i],
                desktop: Some((num, names[num - 1])),
                layout: Some(l.tr("Three columns", "Три колонки")),
                path: match i {
                    0 => "~/src/app/main.rs",
                    2 => "logs/api.log",
                    _ => "~/src/app",
                },
                status: [
                    l.tr("modified", "изменён"),
                    l.tr("123 of 124", "123 из 124"),
                    l.tr("activity", "активность"),
                    l.tr("idle", "свободен"),
                    "",
                    l.tr("watching", "ждёт изменений"),
                    l.tr("exited, code 101", "завершён, код 101"),
                ][i],
                desktop_mark: match i {
                    1 => Some(("●", AMBER)),
                    4 => Some(("!", RED)),
                    _ => None,
                },
                mark: match i {
                    1 => Some(("✕ 1", RED)),
                    2 => Some(("●", AMBER)),
                    4 => Some(("!", RED)),
                    6 => Some((l.tr("code 101", "код 101"), RED)),
                    _ => None,
                },
            }
        };
        let snapshots: [_; 4] = std::array::from_fn(miniature);
        let tests = [cards[1], cards[5], cards[6]];
        let desks: [_; 4] = std::array::from_fn(|i| Desktop {
            title: names[i],
            snapshot: &snapshots[i],
            windows: [&cards[..1], &tests, &cards[2..3], &cards[4..5]][i],
        });
        let sessions = ["app", "infra", "notes"].map(|name| Session {
            id: SessionId(1),
            name,
            desktops: &desks,
        });
        let d = AllDesktops::new(0, 1).render_with(v, &sessions, &|id| {
            if id == WindowId(1) {
                Info {
                    status: l.tr("running 0:41", "идёт 0:41"),
                    ..info(id)
                }
            } else {
                info(id)
            }
        });
        let w = AllWindows::default().render_results(v, &cards[..4], &info, Some("te"));
        let desk = live(v);
        let m = Switcher::new(&cards[..5], false).render_with(v, &desk.cells, &|id| Info {
            status: l.tr("1 test failed", "1 тест упал"),
            ..info(id)
        });
        let comp = Compositor::new(v.tier);
        for (name, layers) in [
            ("03-all-desktops", vec![d]),
            ("04-all-windows", vec![w]),
            ("05-switcher", vec![desk, m]),
        ] {
            let frame = comp.compose(v.width, v.height, &[], &layers);
            if name == "05-switcher" {
                assert_eq!(frame[(1, 0)].symbol(), "≡");
                assert_ne!(frame[(1, 0)].fg, ACC);
                assert!(text(&frame).contains(l.tr("1 test failed", "1 тест упал")));
            }
            export(name, l, v.tier, &frame);
        }
    }
}

fn export(name: &str, l: UiLang, t: UiTier, b: &Buffer) {
    use std::{env, fs, path::PathBuf};
    let suffix = if b.area.width == 80 && b.area.height == 24 {
        "-80x24"
    } else {
        ""
    };
    let file = format!("{name}-{}-{t:?}{suffix}.ansi", l.tr("en", "ru"));
    let bytes = encode_frame(None, b, t);
    let ansi = std::str::from_utf8(&bytes).unwrap();
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    if l == UiLang::En {
        assert!(
            !ansi.chars().any(|c| (0x400..=0x4ff).contains(&(c as u32))),
            "{file}: {text}"
        );
    }
    if t == UiTier::T0 {
        assert!(!ansi.contains("38;2;") && !ansi.contains("48;2;"), "{file}");
        if name == "05-switcher" {
            assert!(text.contains("┏ x _ +"), "{file}");
        }
    }
    let lower = text.to_lowercase();
    for term in [
        "в новое окно терминала",
        "move to new terminal window",
        "можно восстановить",
        "restorable",
        concat!("or", "ca"),
        concat!("oc", "kl"),
    ] {
        assert!(!lower.contains(term), "{file}: {term}");
    }
    let write = |dir: PathBuf| {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(&file), &bytes).unwrap();
    };
    if l == UiLang::Ru
        && t == UiTier::T3
        && let Some(dir) = env::var_os("VIBEMUX_EARLY_FRAMES_DIR")
    {
        write(dir.into());
    }
    if let Some(dir) = env::var_os("VIBEMUX_FIXTURE_MATRIX_DIR") {
        write(dir.into());
    } else {
        let dir = env::temp_dir().join(format!("vibemux-{}-{file}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        write(dir.clone());
        fs::remove_file(dir.join(file)).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

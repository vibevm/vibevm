use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier};
use vibe_mux::{
    model::{MuxState, Pane, Window, WindowLink},
    protocol::*,
    wm::{self, ArrangementIntention, DesktopIntention, WindowPlacement},
};
use vibe_tui_kit::{UiLang, UiTier, UiTokens};
use vibemux::{
    compositor::{CompositorLayer, WindowSurface, encode_frame},
    input::{InputRoute, ShellAction},
    shell::{
        desktop::{chrome::Chrome, green_menu, slim_bar},
        host::{Display, ShellHost, ShellState},
    },
};

fn fixture() -> MuxState {
    let mut m = MuxState::default();
    m.create_session(SessionId(1), "dev".into(), true);
    m.create_session(SessionId(2), "ops".into(), true);
    for i in 1..=2 {
        m.attach(
            ClientId(i),
            SessionId(1),
            ClientCapabilities {
                size: TermSize {
                    cols: 100,
                    rows: 30,
                    xpixel: 0,
                    ypixel: 0,
                },
                tier_t3: true,
                read_only: false,
                ignore_size: false,
                is_ui_client: true,
                label: "ноутбук".into(),
            },
        );
    }
    let session = m.sessions.get_mut(&SessionId(1)).unwrap();
    session.active_window = Some(WindowId(1));
    for (i, name) in ["vibemux", "logs", "build"].into_iter().enumerate() {
        let n = i as u64 + 1;
        let id = WindowId(n);
        session.links.push(WindowLink {
            index: n as u32,
            window: id,
        });
        let mut pane = Pane::new(id);
        pane.activity = i == 1;
        pane.bell = i == 2;
        m.panes.insert(PaneId(n), pane);
        m.windows.insert(
            id,
            Window::new(
                name.into(),
                ArrangementIntention::new(DesktopIntention::Floating(vec![])),
                PaneId(n),
                &session.options,
            ),
        );
    }
    m
}
fn context() -> slim_bar::Context<'static> {
    slim_bar::Context {
        session: SessionId(1),
        client: ClientId(1),
        time: "12:45",
    }
}
fn text(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
const WIDE: Display = Display {
    width: 120,
    height: 36,
    tier: UiTier::T3,
    lang: UiLang::Ru,
};

#[test]
fn panic_discards_the_whole_tick() {
    let mut host = ShellHost::default();
    let snapshot = fixture().snapshot();
    let frame = host.tick(&snapshot, WIDE, |state, _, out| {
        state.green_menu = Some(WindowId(1));
        out.commands.push(BusCommand::Snapshot);
        out.layers.push(green_menu::render(WIDE, 0));
        panic!("fault after overlay");
    });
    assert_eq!(host.restart_count(), 1);
    assert!(frame.commands.is_empty());
    assert_eq!(frame.layers.len(), 1);
    assert_eq!(frame.layers[0].layer, CompositorLayer::Top);
    assert!(text(&frame.layers[0].cells).contains("перезапущена"));
    let next = host.tick(&snapshot, WIDE, |state, model, out| {
        assert_eq!(*state, ShellState::default());
        assert!(std::ptr::eq(model, snapshot.as_ref()));
        out.commands.push(BusCommand::Snapshot);
    });
    assert_eq!(next.commands.len(), 1);
    assert_eq!(host.restart_count(), 1);
}

fn window(d: Display, active: bool, title: &str) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
    b.set_style(b.area, UiTokens::for_tier(d.tier).launcher);
    let hits = Chrome {
        active,
        icon: "◆",
        title,
        path: "~/src",
        floating: true,
        fixed: true,
    }
    .render(d.tier, d.lang, b.area, &mut b);
    assert_eq!(
        [hits.close.x, hits.minimize.x, hits.menu_or_zoom.x],
        [2, 4, 6]
    );
    assert_eq!(b[(8, 0)].symbol(), "◆");
    if d.tier == UiTier::T0 {
        assert_eq!(b[(0, 0)].symbol(), if active { "┏" } else { "┌" });
        assert_eq!(b[(0, 1)].symbol(), if active { "┃" } else { "│" });
        assert_eq!(
            b[(1, d.height - 1)].symbol(),
            if active { "━" } else { "─" }
        );
        assert_eq!(b[(10, 0)].modifier.contains(Modifier::BOLD), active);
        assert_eq!(b[(2, 0)].symbol(), "x");
    } else {
        assert_eq!(b[(2, 0)].symbol(), "●");
    }
    b
}

#[test]
fn localized_frames() {
    let snapshot = fixture().snapshot();
    for lang in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T0, UiTier::T3] {
            for (width, height) in [(120, 36), (100, 15), (90, 25), (80, 24), (66, 20), (40, 11)] {
                let d = Display {
                    lang,
                    tier,
                    width,
                    height,
                };
                let mut host = ShellHost::default();
                let frame = host.desktop(
                    &snapshot,
                    d,
                    context(),
                    [InputRoute::Shell(ShellAction::GreenMenu(WindowId(1)))],
                );
                assert_eq!(frame.zones.top, 1);
                let bar = &frame.layers[0];
                assert_eq!(bar.layer, CompositorLayer::Top);
                let line = text(&bar.cells);
                assert!(
                    line.contains("Ctrl+B") && line.contains("+") && line.contains("12:45"),
                    "{line}"
                );
                assert!(line.contains('●') && line.contains('!'), "{line}");
                assert_eq!(line.contains("vibemux"), width >= 100 && height >= 16);
                if width >= 80 && height >= 16 {
                    assert!(
                        line.contains(
                            lang.tr("dev · 2 clients · 12:45", "dev · 2 клиента · 12:45")
                        )
                    );
                    assert!(line.contains(lang.tr("≡ Ctrl+B — menu", "≡ Ctrl+B — меню")));
                }
                let menu = &frame.layers[1];
                assert_eq!(menu.layer, CompositorLayer::Overlay);
                assert_eq!(menu.exclusive_zone, wm::ExclusiveZones::default());
                let menu_text = text(&menu.cells);
                assert!(menu_text.contains(lang.tr("Floating ○", "Плавающее ○")));
                assert!(menu_text.contains(lang.tr("Close", "Закрыть")));
                assert!(!menu_text.contains("В новое окно терминала"));
                assert!(!menu_text.to_lowercase().contains("terminal window"));
                let active = window(d, true, "shell");
                let inactive = window(d, false, "logs");
                if width >= 66 {
                    assert!(text(&active).contains(lang.tr("floating", "плавает")));
                    assert!(text(&active).contains(lang.tr("Fixed size", "Фиксированный размер")));
                    if tier == UiTier::T3 {
                        assert_eq!(active[(17, 0)].fg, DIM);
                    }
                }
                for b in [&active, &inactive, &bar.cells, &menu.cells] {
                    let ansi = String::from_utf8(encode_frame(None, b, tier)).unwrap();
                    assert_eq!(
                        ansi.contains("38;2;") || ansi.contains("48;2;"),
                        tier == UiTier::T3
                    );
                }
            }
        }
    }
}

#[test]
fn single_session_and_locked_desktop() {
    let mut model = fixture();
    model.sessions.remove(&SessionId(2));
    model
        .windows
        .get_mut(&WindowId(1))
        .unwrap()
        .memory
        .manual_size_lock = true;
    let bar = slim_bar::render(WIDE, &model.snapshot(), context());
    let line = text(&bar.cells);
    assert!(line.contains("dev ·"));
    assert!(line.contains('🔒'));
    model.clients.remove(&ClientId(2));
    let single = text(&slim_bar::render(WIDE, &model.snapshot(), context()).cells);
    assert!(single.contains("dev · 12:45"), "{single:?}");
    assert!(!single.contains("клиент") && !single.contains("client"));
}

use ratatui_core::style::Color;
use vibe_tui_kit::theme::palette::*;
type Line = &'static [(&'static str, Color)];
const CODE: &[Line] = &[
    &[("use ", PINK), ("std::net::TcpListener;", TXT)],
    &[("", TXT)],
    &[
        ("pub fn ", PINK),
        ("main", BLUE),
        ("() -> ", TXT),
        ("Result", TEAL),
        ("<()> {", TXT),
    ],
    &[
        ("    let ", PINK),
        ("cfg = ", TXT),
        ("Config", TEAL),
        ("::load(", TXT),
        ("\"app.toml\"", GREEN),
        (")?;", TXT),
    ],
    &[
        ("    let ", PINK),
        ("listener = ", TXT),
        ("TcpListener", TEAL),
        ("::bind(cfg.addr)?;", TXT),
    ],
    &[("    ", TXT), ("// accept loop, one task per client", DIM)],
    &[
        ("    for ", PINK),
        ("stream ", TXT),
        ("in ", PINK),
        ("listener.incoming() {", TXT),
    ],
    &[
        ("        ", TXT),
        ("spawn", BLUE),
        ("(handle(stream?));", TXT),
    ],
    &[("    }", TXT)],
    &[("    ", TXT), ("Ok", TEAL), ("(())", TXT)],
    &[("}", TXT)],
    &[("", TXT)],
    &[
        ("fn ", PINK),
        ("handle", BLUE),
        ("(s: ", TXT),
        ("TcpStream", TEAL),
        (") -> ", TXT),
        ("Task", TEAL),
        (" {", TXT),
    ],
    &[
        ("    ", TXT),
        ("Task", TEAL),
        ("::new(", TXT),
        ("async move ", PINK),
        ("{", TXT),
    ],
    &[
        ("        let ", PINK),
        ("req = ", TXT),
        ("read_request", BLUE),
        ("(&s).await?;", TXT),
    ],
    &[("        ", TXT), ("route", BLUE), ("(req).await", TXT)],
    &[("    })", TXT)],
    &[("}", TXT)],
];
const TESTS: &[Line] = &[
    &[("$ ", DIM), ("cargo test", TXT)],
    &[("   Compiling ", GREEN), ("app v0.4.0", TXT)],
    &[("    Finished ", GREEN), ("test profile in 6.12s", TXT)],
    &[("running 124 tests", TXT)],
    &[("test api::login ... ", TXT), ("ok", GREEN)],
    &[("test api::logout ... ", TXT), ("ok", GREEN)],
    &[("test db::pool ... ", TXT), ("ok", GREEN)],
    &[("test db::retry ... ", TXT), ("FAILED", RED)],
    &[("test router::match ... ", TXT), ("ok", GREEN)],
    &[("", TXT)],
    &[("failures: db::retry", RED)],
    &[
        ("test result: ", TXT),
        ("FAILED", RED),
        (". 123 passed; 1 failed", TXT),
    ],
];
const LOGS: &[Line] = &[
    &[
        ("14:32:01 ", DIM),
        ("GET  ", BLUE),
        ("/health      ", TXT),
        ("200", GREEN),
    ],
    &[
        ("14:32:02 ", DIM),
        ("GET  ", BLUE),
        ("/users       ", TXT),
        ("200", GREEN),
    ],
    &[
        ("14:32:04 ", DIM),
        ("POST ", AMBER),
        ("/login       ", TXT),
        ("401", RED),
    ],
    &[
        ("14:32:04 ", DIM),
        ("POST ", AMBER),
        ("/login       ", TXT),
        ("200", GREEN),
    ],
    &[
        ("14:32:07 ", DIM),
        ("GET  ", BLUE),
        ("/orders?p=2  ", TXT),
        ("200", GREEN),
    ],
    &[
        ("14:32:09 ", DIM),
        ("GET  ", BLUE),
        ("/orders?p=3  ", TXT),
        ("200", GREEN),
    ],
    &[
        ("14:32:11 ", DIM),
        ("PUT  ", AMBER),
        ("/orders/77   ", TXT),
        ("204", GREEN),
    ],
    &[
        ("14:32:15 ", DIM),
        ("GET  ", BLUE),
        ("/health      ", TXT),
        ("200", GREEN),
    ],
];

#[test]
fn early_frames() {
    variants(render_desktop);
}
fn render_desktop(lang: UiLang, tier: UiTier) {
    let d = Display { lang, tier, ..WIDE };
    let mut model = fixture();
    let session = model.sessions.get_mut(&SessionId(1)).unwrap();
    session.name = "app".into();
    for (i, name) in ["editor", "tests", "logs", "notes"].into_iter().enumerate() {
        let n = i as u64 + 1;
        let id = WindowId(n);
        if i == 3 {
            session.links.push(WindowLink {
                index: 4,
                window: id,
            });
        }
        let mut pane = Pane::new(id);
        pane.activity = i == 1;
        pane.bell = i == 3;
        model.panes.insert(PaneId(n), pane);
        model.windows.insert(
            id,
            Window::new(
                name.into(),
                ArrangementIntention::new(DesktopIntention::Floating(vec![])),
                PaneId(n),
                &session.options,
            ),
        );
    }
    let snapshot = model.snapshot();
    let mut host = ShellHost::default();
    let layouts = [
        (0, 1, 72, 35, "◆", "nvim", "~/src/app/main.rs", None, CODE),
        (
            72,
            1,
            48,
            18,
            "▸",
            "cargo test",
            "~/src/app",
            Some(("✕ 1", RED)),
            TESTS,
        ),
        (
            72,
            19,
            48,
            17,
            "≡",
            "tail -f",
            "logs/api.log",
            Some(("●", AMBER)),
            LOGS,
        ),
    ];
    let buffers: Vec<_> = layouts
        .iter()
        .enumerate()
        .map(|(i, &(_, _, w, h, icon, title, path, badge, lines))| {
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            let style = UiTokens::for_tier(d.tier).launcher;
            b.set_style(b.area, style);
            let hits = Chrome {
                active: i == 0,
                icon,
                title,
                path,
                floating: false,
                fixed: false,
            }
            .render_with_badge(d.tier, d.lang, b.area, &mut b, badge);
            for (j, line) in lines.iter().enumerate() {
                let mut x = hits.content.x;
                for &(part, fg) in *line {
                    b.set_string(x, hits.content.y + j as u16, part, style.fg(fg));
                    x += ratatui_core::text::Span::raw(part).width() as u16;
                }
            }
            b
        })
        .collect();
    let windows: Vec<_> = layouts
        .iter()
        .enumerate()
        .map(|(i, &(x, y, w, h, ..))| WindowSurface {
            placement: WindowPlacement {
                id: i as u64,
                rect: wm::Rect::new(x, y, w, h),
                floating: false,
                minimized: false,
                z_order: 0,
            },
            cells: &buffers[i],
            active: i == 0,
            size_owner: true,
            fixed_size: false,
        })
        .collect();
    for (name, menu) in [("01-desktop", false), ("15-green-button-menu", true)] {
        if menu {
            host.tick(&snapshot, d, |s, _, _| {
                s.green_menu = Some(WindowId(1));
                s.selected = 10;
            });
        }
        let frame = host.desktop_with_target(
            &snapshot,
            d,
            slim_bar::Context {
                time: "14:32",
                ..context()
            },
            [],
            Some(green_menu::Target {
                title: layouts[0].5,
                desktop: "editor",
                number: 1,
                floating: false,
                hovered: Some(1),
            }),
            None,
        );
        let mut b = frame.compose(d, &windows);
        if menu {
            b[(7, 1)].set_symbol("↖").set_style(
                UiTokens::for_tier(d.tier)
                    .launcher
                    .add_modifier(Modifier::BOLD),
            );
        }
        export(name, lang, tier, &b);
        if lang != UiLang::Ru || tier != UiTier::T3 {
            continue;
        }
        if menu {
            assert!(text(&b).contains("Окно nvim · стол 1 editor"));
        }
        export(name, lang, tier, &b);
        if lang != UiLang::Ru || tier != UiTier::T3 {
            continue;
        }
        if menu {
            assert!(text(&b).contains("Окно уедет на новый стол справа"));
            assert!(!text(&b).contains("В новое окно терминала"));
            assert_eq!(b[(6, 11)].symbol(), "─");
            assert_eq!(b[(48, 12)].symbol(), "G");
            assert!(text(&b).contains("Двигать с клавиатуры"));
            assert_eq!(b[(4, 21)].symbol(), "╰");
        }
        assert_eq!(b[(72, 1)].fg, FAINT);
        assert_eq!(b[(74, 1)].fg, FAINT);
        assert_eq!(b[(71, 35)].symbol(), "╯");
    }
}

fn variants(render: fn(UiLang, UiTier)) {
    for lang in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            render(lang, tier);
        }
    }
}

fn export(name: &str, l: UiLang, t: UiTier, b: &Buffer) {
    use std::{env, fs, path::PathBuf};
    let file = format!("{name}-{}-{t:?}.ansi", l.tr("en", "ru"));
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
        assert!(text.contains("┏ x _ +"), "{file}");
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

#[test]
fn green_menu_grid_shortcut_and_fixed_intent() {
    use green_menu::Action::*;
    assert_eq!(green_menu::action(11), Some(GridSlot));
    assert_eq!(green_menu::action(13), Some(FixedSize));
    assert_eq!(green_menu::action(14), Some(Minimize));
    for (lang, label) in [
        (UiLang::En, "Fixed size"),
        (UiLang::Ru, "Фиксированный размер"),
    ] {
        let menu = green_menu::render(Display { lang, ..WIDE }, 13);
        let body = text(&menu.cells);
        assert!(body.contains("Ctrl+B G"));
        assert!(!body.contains("Ctrl+B g"));
        assert!(body.contains(label));
    }
}

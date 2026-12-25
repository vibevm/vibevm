use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use vibe_mux::{
    protocol::{BusCommand, ClientId, WindowId},
    wm::{self, split::SplitNode, *},
};
use vibe_tui_kit::{UiLang, UiTier, theme::palette::*, widgets::RibbonMode};
use vibemux::{
    compositor::*,
    input::*,
    shell::desktop::{dock::*, floating::*, resize_ui::*, ribbon::*},
};

const LARGE: Rect = Rect::new(0, 0, 120, 36);
const SMALL: Rect = Rect::new(0, 0, 66, 20);
const TINY: Rect = Rect::new(0, 0, 40, 11);
fn geometry(r: Rect) -> wm::Rect {
    wm::Rect::new(r.x, r.y, r.width, r.height)
}
fn text(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
fn capture(name: &str, lang: UiLang, tier: UiTier, b: Buffer) {
    let bytes = encode_frame(None, &b, tier);
    assert!(!bytes.is_empty());
    if tier == UiTier::T0 {
        let ansi = String::from_utf8_lossy(&bytes);
        assert!(!ansi.contains(";38;2;") && !ansi.contains(";48;2;"));
    }
    export(name, lang, tier, &b, &bytes);
}
fn desktop(float: bool) -> ArrangementIntention {
    let desktop = if float {
        DesktopIntention::Floating(vec![])
    } else {
        DesktopIntention::Tiled(SplitNode::Leaf(1))
    };
    ArrangementIntention {
        desktop,
        grid_windows: vec![],
        floating_overlay: None,
        zoomed: None,
        minimized: (2..if float { 5 } else { 4 })
            .map(|id| MinimizedEntry {
                id,
                anchor: RestoreAnchor::Tiled { path: vec![] },
            })
            .collect(),
    }
}
fn item(id: WindowId) -> DockItem<'static> {
    if id == WindowId(2) {
        DockItem {
            icon: "▸",
            title: "npm run dev",
            activity: true,
        }
    } else if id == WindowId(4) {
        DockItem {
            icon: "≡",
            title: "htop",
            activity: false,
        }
    } else {
        DockItem {
            icon: "◆",
            title: "psql prod",
            activity: false,
        }
    }
}
#[test]
fn reservations_and_routes() {
    use DockVisibility::{Always, Off};
    use RibbonMode::*;
    let (t, l) = (UiTier::T3, UiLang::En);
    assert!(ribbon(LARGE, t, l, AutoHide, false, 'w').is_none());
    for (mode, rows) in [(AutoHide, 0), (TabsOnly, 1), (Expanded, 3)] {
        let r = ribbon(LARGE, t, l, mode, mode == AutoHide, 'w').unwrap();
        assert_eq!(r.surface.exclusive_zone.top, rows);
        assert_eq!(r.surface.rect.height, if rows == 0 { 7 } else { rows });
        assert_eq!(
            r.surface.layer,
            if rows == 0 {
                CompositorLayer::Overlay
            } else {
                CompositorLayer::Top
            }
        );
        assert!(
            r.hits
                .iter()
                .any(|(_, a)| *a == ShellAction::SearchEverywhere)
        );
    }
    let mut router = InputRouter::new(LeaderKey::CtrlB).with_tips(key_tips(l));
    let mut press = |key| {
        router.key(
            key,
            std::time::Instant::now(),
            ClientId(1),
            WindowId(1),
            &[],
        )
    };
    press(LeaderKey::CtrlB.key());
    let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    assert!(matches!(
        press(key('w')),
        InputRoute::Shell(ShellAction::RibbonTab('W'))
    ));
    assert!(matches!(
        press(key('n')),
        InputRoute::Shell(ShellAction::RibbonAction("new-window"))
    ));
    let mut d = desktop(false);
    for (setting, reveal, visible) in [
        (Always, false, true),
        (DockVisibility::AutoHide, false, false),
        (DockVisibility::AutoHide, true, true),
        (Off, true, false),
    ] {
        assert_eq!(
            dock(LARGE, t, l, &d, setting, reveal, item).is_some(),
            visible
        );
    }
    let view = dock(SMALL, t, l, &d, Always, false, item).unwrap();
    assert!(!text(&view.surface.cells).contains("npm"));
    let map = HitMap {
        area: geometry(SMALL),
        layers: &view.hits,
        windows: &[],
    };
    let pos = view.hits[0].0;
    assert!(matches!(
        MouseRouter::default()
            .down(&map, pos.x, pos.y, &[])
            .as_slice(),
        [InputRoute::Shell(ShellAction::DockItem(WindowId(2)))]
    ));
    d.minimized.clear();
    assert!(dock(LARGE, t, l, &d, Always, true, item).is_none());
    assert!(matches!(
        fit_terminal(ClientId(7), WindowId(1)),
        BusCommand::RefreshClient {
            client: ClientId(7),
            window: WindowId(1)
        }
    ));
}

#[rustfmt::skip]
const CODE: &[&[(&str, Color)]] = &[
    &[("use ", PINK), ("std::net::TcpListener;", TXT)],
    &[("", TXT)],
    &[("pub fn ", PINK), ("main", BLUE), ("() -> ", TXT), ("Result", TEAL), ("<()> {", TXT)],
    &[("    let ", PINK), ("cfg = ", TXT), ("Config", TEAL), ("::load(", TXT), ("\"app.toml\"", GREEN), (")?;", TXT)],
    &[("    let ", PINK), ("listener = ", TXT), ("TcpListener", TEAL), ("::bind(cfg.addr)?;", TXT)],
    &[("    ", TXT), ("// accept loop, one task per client", DIM)],
    &[("    for ", PINK), ("stream ", TXT), ("in ", PINK), ("listener.incoming() {", TXT)],
    &[("        ", TXT), ("spawn", BLUE), ("(handle(stream?));", TXT)],
    &[("    }", TXT)],
    &[("    ", TXT), ("Ok", TEAL), ("(())", TXT)],
    &[("}", TXT)],
    &[("", TXT)],
    &[("fn ", PINK), ("handle", BLUE), ("(s: ", TXT), ("TcpStream", TEAL), (") -> ", TXT), ("Task", TEAL), (" {", TXT)],
    &[("    ", TXT), ("Task", TEAL), ("::new(", TXT), ("async move ", PINK), ("{", TXT)],
    &[("        let ", PINK), ("req = ", TXT), ("read_request", BLUE), ("(&s).await?;", TXT)],
    &[("        ", TXT), ("route", BLUE), ("(req).await", TXT)],
    &[("    })", TXT)],
    &[("}", TXT)],
];
#[rustfmt::skip]
const TESTS: &[&[(&str, Color)]] = &[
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
    &[("test result: ", TXT), ("FAILED", RED), (". 123 passed; 1 failed", TXT)],
];
#[rustfmt::skip]
const LOGS: &[&[(&str, Color)]] = &[
    &[("14:32:01 ", DIM), ("GET  ", BLUE), ("/health      ", TXT), ("200", GREEN)],
    &[("14:32:02 ", DIM), ("GET  ", BLUE), ("/users       ", TXT), ("200", GREEN)],
    &[("14:32:04 ", DIM), ("POST ", AMBER), ("/login       ", TXT), ("401", RED)],
    &[("14:32:04 ", DIM), ("POST ", AMBER), ("/login       ", TXT), ("200", GREEN)],
    &[("14:32:07 ", DIM), ("GET  ", BLUE), ("/orders?p=2  ", TXT), ("200", GREEN)],
    &[("14:32:09 ", DIM), ("GET  ", BLUE), ("/orders?p=3  ", TXT), ("200", GREEN)],
    &[("14:32:11 ", DIM), ("PUT  ", AMBER), ("/orders/77   ", TXT), ("204", GREEN)],
    &[("14:32:15 ", DIM), ("GET  ", BLUE), ("/health      ", TXT), ("200", GREEN)],
];
#[rustfmt::skip]
const HTOP: &[&[(&str, Color)]] = &[
    &[("  CPU ", DIM), ("[", TXT), ("|||||||||||        ", GREEN), ("38%]", TXT)],
    &[("  Mem ", DIM), ("[", TXT), ("||||||||||||||     ", BLUE), ("5.1G]", TXT)],
    &[("", TXT)],
    &[("  PID USER   CPU% COMMAND", DIM)],
    &[(" 4121 dev    31.0 ", TXT), ("cargo test", TEAL)],
    &[(" 3990 dev     6.2 ", TXT), ("nvim main.rs", TEAL)],
    &[(" 4007 dev     1.1 ", TXT), ("tail -f api.log", TEAL)],
];

fn terminal(lines: &[&[(&str, Color)]]) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, 80, lines.len() as u16));
    for (y, row) in lines.iter().enumerate() {
        let mut x = 0;
        for (s, fg) in *row {
            b.set_string(x, y as u16, *s, Style::default().fg(*fg).bg(PANEL));
            x += s.chars().count() as u16;
        }
    }
    b
}
struct Scene {
    b: Buffer,
    t: UiTier,
    l: UiLang,
}
impl Scene {
    fn new(a: Rect, t: UiTier, l: UiLang, dim: f32) -> Self {
        let b = backdrop(
            Compositor::new(t).compose(a.width, a.height, &[], &[]),
            t,
            dim,
        )
        .cells;
        Self { b, t, l }
    }
    fn bar(&mut self, float: bool) {
        let tabs: Vec<_> = ["editor", "tests", "logs", "notes"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| DesktopTab {
                name,
                active: i == usize::from(float),
                activity: i == 1,
                bell: i == 3,
            })
            .collect();
        let a = self.b.area;
        let right = if a == SMALL {
            format!("app · {}×{}", a.width, a.height)
        } else {
            self.l
                .tr("app · 2 clients · 14:32", "app · 2 клиента · 14:32")
                .to_owned()
        };
        desktop_bar(&mut self.b, self.t, self.l, float, &tabs, &right);
    }
    fn pane(&mut self, r: Rect, index: usize, active: bool, raised: bool) {
        let (title, path, badge, lines) = match index {
            0 => (
                "◆ nvim",
                if r.width < 40 {
                    "main.rs"
                } else {
                    "~/src/app/main.rs"
                },
                None,
                CODE,
            ),
            1 => (
                "▸ cargo test",
                "~/src/app",
                (!active).then_some(("✕ 1", RED)),
                TESTS,
            ),
            2 => ("≡ tail -f", "logs/api.log", Some(("●", AMBER)), LOGS),
            _ => ("▦ htop", "", None, HTOP),
        };
        if raised {
            shadow(&mut self.b, r, self.t);
        }
        Pane {
            title,
            path,
            badge,
            floating: index == 3,
            active,
            content: &terminal(lines),
        }
        .paint(&mut self.b, r, self.t, self.l);
    }
    fn tiles(&mut self, r: Rect, active: bool) {
        let left = r.width * 3 / 5;
        let h = r.height.div_ceil(2);
        self.pane(Rect { width: left, ..r }, 0, active, false);
        self.pane(
            Rect::new(r.x + left, r.y, r.width - left, h),
            1,
            false,
            false,
        );
        self.pane(
            Rect::new(r.x + left, r.y + h, r.width - left, r.height - h),
            2,
            false,
            false,
        );
    }
    fn save(self, name: &str) {
        capture(
            name,
            self.l,
            self.t,
            Compositor::new(self.t).compose(
                self.b.area.width,
                self.b.area.height,
                &[],
                &[backdrop(self.b, self.t, 0.0)],
            ),
        );
    }
}
fn large_frames(l: UiLang, t: UiTier) {
    let mut s = Scene::new(LARGE, t, l, 0.0);
    s.tiles(Rect::new(0, 1, 120, 35), true);
    let ribbon = ribbon(LARGE, t, l, RibbonMode::AutoHide, true, 'D').unwrap();
    assert!(ribbon.surface.opacity_dim);
    ribbon.paint(&mut s.b, t);
    assert!(text(&s.b).contains(l.tr("Desktops", "Столы")));
    assert!(!text(&s.b).contains("[w]"));
    s.save("02-ribbon");
    let view = |float| {
        dock(
            LARGE,
            t,
            l,
            &desktop(float),
            DockVisibility::Always,
            false,
            item,
        )
        .unwrap()
    };
    let pill = view(true).surface;
    assert_eq!(pill.exclusive_zone.bottom, 0);
    let chips = text(&pill.cells);
    assert!(chips.starts_with('▐') && chips.ends_with('▌') && chips.contains("npm run dev  ●"));
    assert!(chips.contains(l.tr("Minimized", "Свёрнутые")) && !chips.contains(['+', '(', ')']));
    let mut s = Scene::new(LARGE, t, l, 0.0);
    s.bar(true);
    let windows = [Rect::new(3, 3, 58, 20), Rect::new(24, 17, 50, 12)];
    s.pane(windows[0], 0, false, true);
    s.pane(windows[1], 2, false, true);
    let preview_for = |scene: &Buffer| {
        snap_preview(
            scene,
            wm::Rect::new(3, 2, 116, 32),
            &windows,
            Direction::Right,
            t,
            l,
        )
    };
    let preview = preview_for(&s.b);
    for y in 17..=28 {
        assert_eq!(preview.cells[(61, y)].symbol(), "┆");
    }
    let mut occupied = s.b.clone();
    occupied[(61, 20)].set_symbol("X");
    assert_eq!(preview_for(&occupied).cells[(61, 20)].symbol(), "X");
    assert!(text(&preview.cells).contains(l.tr("Right half", "Правая половина")));
    s.b.merge(&preview.cells);
    s.pane(Rect::new(78, 8, 46, 15), 1, true, true);
    s.b[(113, 8)]
        .set_symbol("↖")
        .set_fg(TXT)
        .modifier
        .insert(Modifier::BOLD);
    s.b.merge(&pill.cells);
    s.save("14-floating-snap-dock");
    let mut row = view(false);
    row.hover(WindowId(2), t);
    assert_eq!(
        (row.surface.rect.width, row.surface.exclusive_zone.bottom),
        (120, 1)
    );
    let mut s = Scene::new(LARGE, t, l, 0.0);
    s.bar(false);
    s.tiles(Rect::new(0, 1, 120, 34), false);
    let drag = drag_handle(&s.b, Rect::new(72, 2, 1, 15), t);
    s.b.merge(&drag.cells);
    s.pane(Rect::new(30, 8, 52, 11), 3, true, true);
    s.b.merge(&row.surface.cells);
    assert!(text(&s.b).contains(l.tr("◱ floating", "◱ плавает")) && text(&s.b).contains("↔ 72|48"));
    s.save("16-tiled-float-dock");
    let mut s = Scene::new(LARGE, t, l, 0.35);
    let a = Rect::new(0, 0, 100, 31);
    let mut laptop = Scene::new(a, t, l, 0.0);
    laptop.tiles(a, true);
    second_client(
        &mut s.b,
        t,
        l,
        l.tr("laptop", "ноутбук"),
        l.tr("laptop", "ноутбука"),
        Size {
            cols: 100,
            rows: 30,
        },
        &laptop.b,
    );
    assert!(text(&s.b).contains("100×30 · Ctrl+B r"));
    s.save("21-resize-second-client");
}
fn small_frames(l: UiLang, t: UiTier) {
    let r = ribbon(SMALL, t, l, RibbonMode::Expanded, false, 'w').unwrap();
    assert_eq!(r.surface.exclusive_zone.top, 1);
    assert!(text(&r.surface.cells).contains(" n "));
    let mut s = Scene::new(SMALL, t, l, 0.0);
    s.bar(false);
    s.pane(Rect::new(0, 1, 38, 19), 0, true, false);
    let r = Rect::new(38, 1, 28, 19);
    let stack = ProjectedTile::Stack {
        rect: geometry(r),
        tabs: vec![2, 3, 4],
        active: 2,
    };
    paint_stack(
        &mut s.b,
        &stack,
        t,
        l,
        |id| ["▸ test", "≡ log", "▦ htop"][id.0 as usize - 2],
        &terminal(&TESTS[3..]),
    );
    assert!(text(&s.b).contains(l.tr("Stack", "Стопка")));
    assert_eq!(s.b[(38, 1)].symbol(), "╭");
    assert_eq!(s.b[(40, 18)].symbol(), l.tr("S", "С"));
    assert!((39..65).all(|x| s.b[(x, 19)].symbol() == "─"));
    let mut summary = ProjectionSummary {
        size_class: SizeClass::Compact,
        stacked_count: 2,
        clamped_floating: false,
        tiny_hidden_count: 0,
    };
    let old = Size {
        cols: 120,
        rows: 36,
    };
    let hud = resize_hud(SMALL, t, l, old, &summary);
    assert_eq!(hud.layer, CompositorLayer::Overlay);
    assert!(text(&hud.cells).contains(l.tr("2 windows stacked", "2 окна в стопке")));
    assert!(text(&hud.cells).contains("120×36 → 66×20"));
    summary.stacked_count = 0;
    assert_eq!(resize_hud(SMALL, t, l, old, &summary).rect.height, 3);
    shadow(&mut s.b, hud.rect, t);
    s.b.merge(&hud.cells);
    s.save("20-resize-compact-stack");
    let mut content = terminal(&CODE[2..]);
    for c in &mut content.content {
        if c.fg == Color::Reset {
            c.set_fg(TXT).set_bg(PANEL);
        }
    }
    let b = tiny_desktop(TINY, t, l, "◆ nvim", 2, &content);
    assert_eq!(b.area, TINY);
    assert!(text(&b).contains(l.tr("40×11 · 2 more ·  Ctrl+B ↓", "40×11 · ещё 2 ·  Ctrl+B ↓")));
    assert_eq!(b[(0, 0)].symbol(), "p");
    Scene { b, t, l }.save("22-resize-tiny");
}
#[test]
fn localized_frames() {
    for l in [UiLang::Ru, UiLang::En] {
        for t in [UiTier::T3, UiTier::T0] {
            large_frames(l, t);
            small_frames(l, t);
        }
    }
}

fn export(name: &str, l: UiLang, t: UiTier, b: &Buffer, bytes: &[u8]) {
    use std::{env, fs, path::PathBuf};
    let file = format!("{name}-{}-{t:?}.ansi", l.tr("en", "ru"));
    let ansi = std::str::from_utf8(bytes).unwrap();
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    if l == UiLang::En {
        assert!(
            !ansi.chars().any(|c| (0x400..=0x4ff).contains(&(c as u32))),
            "{file}: {text}"
        );
    }
    if t == UiTier::T0 {
        assert!(!ansi.contains("38;2;") && !ansi.contains("48;2;"), "{file}");
        if !matches!(name, "02-ribbon" | "22-resize-tiny") {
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
        fs::write(dir.join(&file), bytes).unwrap();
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
fn small_ribbons_use_keytips_only() {
    for (cols, rows, class) in [(80, 24, SizeClass::Compact), (100, 15, SizeClass::Tiny)] {
        assert_eq!(SizeClass::from_outer(Size { cols, rows }), class);
        let r = ribbon(
            Rect::new(0, 0, cols, rows),
            UiTier::T3,
            UiLang::En,
            RibbonMode::Expanded,
            true,
            'D',
        )
        .unwrap();
        let line = text(&r.surface.cells);
        assert!(line.contains('▣') && line.contains('C'));
        assert!(!line.contains("desktop") && !line.contains("Search"));
    }
}

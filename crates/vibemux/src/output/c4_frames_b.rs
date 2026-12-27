#![deny(unsafe_code)]
use super::*;
use std::{fs, path::PathBuf, time::Instant};
use vibe_mux::{
    bus::CommandBus,
    model::{MuxState, Pane, Window, WindowLink},
    protocol::{ClientCapabilities, CommandResult, PaneId, SessionId, TermSize, WindowId},
    term::Terminal,
    wm::{ArrangementIntention, DesktopIntention, split::SplitNode},
};
const CLIENT: ClientId = ClientId(1);
const DISPLAY: Display = Display {
    width: 120,
    height: 36,
    tier: UiTier::T3,
    lang: UiLang::Ru,
};

fn fixture(activity: bool) -> (MuxState, Surfaces) {
    let mut m = MuxState::default();
    let sid = SessionId(1);
    let wid = WindowId(1);
    m.create_session(sid, "demo".into(), true);
    assert!(m.attach(
        CLIENT,
        sid,
        ClientCapabilities {
            size: TermSize {
                cols: 120,
                rows: 36,
                xpixel: 0,
                ypixel: 0
            },
            tier_t3: true,
            read_only: false,
            ignore_size: false,
            is_ui_client: true,
            label: "tty1".into(),
        }
    ));
    let s = m.sessions.get_mut(&sid).unwrap();
    s.active_window = Some(wid);
    s.links.push(WindowLink {
        index: 0,
        window: wid,
    });

    let ids = if activity {
        (1..=12).collect::<Vec<_>>()
    } else {
        vec![1, 2]
    };
    let mut tree = SplitNode::Leaf(1);
    for id in ids.iter().skip(1) {
        assert!(tree.hsplit(1, *id));
    }
    let mut layout = ArrangementIntention::new(DesktopIntention::Tiled(tree));
    let mut surfaces = Surfaces::new();
    for id in ids {
        let mut pane = Pane::new(wid);
        pane.title = match id {
            1 => "cargo test",
            2 => "Сборка",
            3 => "Почта",
            4 => "Тесты",
            5 => "Сайт",
            _ => "Терминал",
        }
        .into();
        if activity && id != 1 {
            assert!(layout.minimize(id));
            pane.minimized = true;
            pane.activity = id == 2;
            pane.bell = id == 3;
            pane.exit_code = match id {
                4 => Some(1),
                5 => Some(0),
                _ => None,
            };
        }
        m.panes.insert(PaneId(id), pane);
        let mut term = Terminal::new(50, 14, 0);
        term.feed(if id==1 {b"$ cargo test\r\n\r\nrunning 2 tests\r\ntest parser ... ok\r\ntest config ... FAILED\r\n\r\nerror: test failed"}else{b"$ pwd\r\n~/src/demo\r\n$ "});
        surfaces.insert(PaneId(id), Arc::new(term.grid().clone()));
    }
    m.windows.insert(
        wid,
        Window::new("Код".into(), layout, PaneId(1), &s.options),
    );
    s.links.push(WindowLink {
        index: 1,
        window: WindowId(2),
    });
    m.windows.insert(
        WindowId(2),
        Window::new(
            "Тесты".into(),
            ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(20))),
            PaneId(20),
            &s.options,
        ),
    );
    m.panes.insert(PaneId(20), Pane::new(WindowId(2)));
    (m, surfaces)
}
pub(super) struct Live {
    pub(super) state: MuxState,
    pub(super) surfaces: Surfaces,
    host: ShellHost,
    pub(super) router: InputRouter,
    pub(super) views: Views,
    lang: UiLang,
    pub(super) rows: Vec<String>,
    pub(super) frame: Option<ratatui_core::buffer::Buffer>,
    pub(super) ansi: Vec<u8>,
}
impl Live {
    pub(super) fn new(minimized: bool) -> Self {
        Self::new_lang(minimized, DISPLAY.lang)
    }
    pub(super) fn new_lang(minimized: bool, lang: UiLang) -> Self {
        let d = Display { lang, ..DISPLAY };
        let (state, surfaces) = fixture(minimized);
        Self {
            state,
            surfaces,
            host: ShellHost::default(),
            router: InputRouter::default().with_tips(ribbon::key_tips(lang)),
            views: {
                let mut views = Views::default();
                views.load_config(d);
                views
            },
            lang,
            rows: vec![],
            frame: None,
            ansi: vec![],
        }
    }
    pub(super) fn tick(&mut self, bytes: &[u8]) -> Pending {
        let d = Display {
            lang: self.lang,
            ..DISPLAY
        };
        let compositor = Compositor::new(d.tier);
        let mut out = Pending::default();
        let f = dispatch(
            &mut self.host,
            &self.state.snapshot(),
            d,
            CLIENT,
            &self.surfaces,
            &mut self.router,
            &mut self.views,
            &compositor,
            bytes,
            None,
            &mut out,
        );
        assert_eq!(self.host.restart_count(), 0);
        for cmd in f.commands {
            assert!(matches!(
                self.state.dispatch(cmd, Instant::now()),
                CommandResult::Ok
            ));
        }
        let b = compositor.compose(d.width, d.height, &[], &f.layers);
        self.rows = b
            .content
            .chunks(120)
            .map(|row| row.iter().map(|c| c.symbol()).collect())
            .collect();
        self.ansi = encode_frame(None, &b, d.tier);
        self.frame = Some(b);
        out
    }
    fn save(&self, name: &str) {
        if let Some(dir) = std::env::var_os("VIBEMUX_C4_FRAMES_DIR").map(PathBuf::from) {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{name}-ru-T3.ansi")), &self.ansi).unwrap();
        }
    }
}

impl Live {
    pub(super) fn menu(&mut self, n: usize) {
        self.tick(b"\x02");
        self.tick(b">");
        for _ in 0..n {
            self.tick(b"\x1b[B");
        }
    }
}
#[test]
fn command_footer() {
    let mut l = Live::new(false);
    l.state.panes.get_mut(&PaneId(1)).unwrap().exit_code = Some(101);
    l.tick(b"");
    assert!(
        l.rows
            .join("")
            .contains("Код выхода 101 · R — перезапустить · Enter — закрыть")
    );
    l.save("02-command-exit-footer");
    for k in ["R", "r", "К", "к"] {
        assert_eq!(
            l.tick(k.as_bytes()).script.as_deref(),
            Some("respawn-pane -k -t %1")
        );
    }
    assert_eq!(l.tick(b"\r").script.as_deref(), Some("kill-pane -t %1"));
    l.state
        .clients
        .get_mut(&CLIENT)
        .unwrap()
        .capabilities
        .read_only = true;
    assert!(l.tick(b"\r").script.is_none());
}
#[test]
fn dock_focus_and_badges() {
    let mut l = Live::new(true);
    l.tick(b"\x1b[<35;16;35M");
    for mark in ["●", "!", "×1", "✓0", " +", "клик — вернуть"] {
        assert!(l.rows[35].contains(mark), "{}", l.rows[35]);
    }
    l.save("03-dock-badges-overflow");
    assert_eq!(
        l.tick(b"\r").script.as_deref(),
        Some("restore-window -t %2")
    );
}
#[test]
fn desktop_choices() {
    let mut l = Live::new(false);
    l.menu(15);
    l.tick(b"\x1b[C");
    l.tick(b"\x1b[B");
    let frame = l.rows.join("");
    for text in ["✓ 1 Код", "2 Тесты", "+ Новый стол"] {
        assert!(frame.contains(text), "{frame}");
    }
    l.save("04-green-menu-to-desktop");
    l.tick(b"\x1b[D");
    assert!(l.views.pointer.submenu.is_none());
    l.tick(b"\r");
    l.tick(b"\x1b[B");
    assert_eq!(
        l.tick(b"\r").script.as_deref(),
        Some("join-pane -s %1 -t @2")
    );
    l.menu(15);
    l.tick(b"\r");
    l.tick(b"\x1b[B");
    l.tick(b"\x1b[B");
    assert_eq!(l.tick(b"\r").script.as_deref(), Some("break-pane"));
}
#[test]
fn move_preview_cancel_confirm() {
    let mut l = Live::new(false);
    l.menu(16);
    l.tick(b"\r");
    assert!(l.tick(b"\x1b[C").script.unwrap().starts_with("swap-pane"));
    l.tick(b"\r");
    assert!(!l.state.panes[&PaneId(1)].floating);
    let work = l.views.pointer.area;
    let r = vibe_mux::wm::Rect::new(0, work.y, 60, work.height);
    let anchor = vibe_mux::wm::floating::FloatingAnchor::nearest(r, work);
    l.state.dispatch(
        vibe_mux::protocol::BusCommand::PlaceFloating {
            window: WindowId(1),
            pane: PaneId(1),
            anchor,
        },
        Instant::now(),
    );
    let initial = l.state.windows[&WindowId(1)].intention.floating_overlay;
    assert!(initial.is_some());
    l.menu(16);
    l.tick(b"\r");
    let orig = l.views.pointer.moving.unwrap().1;
    l.tick(b"\x1b[C");
    l.tick(b"\x1b[1;2D");
    let preview = l.views.pointer.moving.unwrap().1;
    assert_eq!(preview.x, orig.x + 1);
    assert_eq!(preview.width, orig.width - 1);
    assert!(l.rows[35].contains("Shift+стрелки"));
    assert!(
        l.rows
            .join("")
            .contains(&format!("{}×{}", preview.width, preview.height))
    );
    assert!(l.rows.iter().any(|row| row.contains("59×35 ◱ плавает")));
    l.save("05-move-with-keyboard");
    l.tick(b"\x1b[1;2A");
    assert_eq!(l.views.pointer.moving.unwrap().1.height, orig.height - 1);
    l.tick(b"\x1b[1;2B");
    l.tick(b"\x1b[1;2C");
    let r = l.views.pointer.moving.unwrap().1;
    assert_eq!((r.width, r.height), (orig.width, orig.height));
    l.tick(b"\x1b");
    assert_eq!(
        l.state.windows[&WindowId(1)].intention.floating_overlay,
        initial
    );
    l.menu(16);
    l.tick(b"\r");
    l.tick(b"\x1b[C");
    l.tick(b"\r");
    assert!(
        l.state.windows[&WindowId(1)]
            .intention
            .floating_overlay
            .is_some()
    );
}
#[test]
fn title_double_click() {
    let mut l = Live::new(false);
    l.tick(b"");
    let y = l
        .rows
        .iter()
        .position(|row| row.contains("cargo test") && row.contains("●"))
        .unwrap();
    let click = format!("\x1b[<0;12;{y}M");
    assert_eq!(
        l.tick(click.as_bytes()).script.as_deref(),
        Some("select-pane -t %1")
    );
    assert_eq!(
        l.tick(click.as_bytes()).script.as_deref(),
        Some("resize-pane -Z")
    );
}

#[test]
fn hover_inactive_lights() {
    use vibe_tui_kit::theme::palette::*;
    let mut l = Live::new(false);
    l.tick(b"");
    let y = l
        .rows
        .iter()
        .position(|row| row.contains("cargo test") && row.contains("●"))
        .unwrap() as u16;
    let x = (50..120)
        .find(|&x| l.frame.as_ref().unwrap()[(x, y)].symbol() == "●")
        .unwrap();
    assert_eq!(l.frame.as_ref().unwrap()[(x, y)].fg, FAINT);
    l.tick(format!("\x1b[<35;{x};{y}M").as_bytes());
    for (dx, color) in [(0, RED), (2, AMBER), (4, GREEN)] {
        assert_eq!(l.frame.as_ref().unwrap()[(x + dx, y)].fg, color);
    }
    l.tick(b"\x1b[<35;0;0M");
    assert_eq!(l.frame.as_ref().unwrap()[(x, y)].fg, FAINT);
}

#[test]
fn ribbon_hover_shows_shortcut_and_restores_hint() {
    use crate::input::LeaderKey;
    for (leader, prefix, shortcut) in [
        (LeaderKey::CtrlB, b"\x02".as_slice(), "Ctrl+B c"),
        (LeaderKey::F12, b"\x1b[24~".as_slice(), "F12 c"),
    ] {
        let mut l = Live::new(false);
        l.views.set_test_leader(leader);
        l.router = InputRouter::new(leader).with_tips(ribbon::key_tips(DISPLAY.lang));
        l.tick(prefix);
        let (r, _) = *l
            .views
            .pointer
            .ribbon
            .iter()
            .find(|(_, a)| {
                matches!(
                    a,
                    crate::input::ShellAction::RibbonAction("new-desktop" | "new-window")
                )
            })
            .unwrap();
        let hint = l
            .rows
            .iter()
            .find(|row| row.contains("Буква — команда"))
            .unwrap()
            .clone();
        l.tick(format!("\x1b[<35;{};{}M", r.x, r.y).as_bytes());
        assert!(l.rows.join("").contains(shortcut));
        l.tick(b"\x1b[<35;0;0M");
        assert!(l.rows.contains(&hint));
    }
}

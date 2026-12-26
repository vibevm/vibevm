#![deny(unsafe_code)]
use super::{Views, settings};
use crate::{
    compositor::{Compositor, encode_frame},
    input::{InputRouter, LeaderKey},
    output::in_server_host::{Pending, dispatch},
    services::launcher::LauncherService,
    shell::{
        desktop::ribbon,
        host::{Display, ShellHost},
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use vibe_app::SystemScanEnv;
use vibe_mux::{
    model::{MuxState, Pane, Window, WindowLink},
    protocol::{ClientCapabilities, ClientId, PaneId, SessionId, TermSize, WindowId},
    server::Surfaces,
    term::Terminal,
    wm::{
        ArrangementIntention, DesktopIntention, FloatingEntry, Rect,
        floating::FloatingAnchor,
        split::{Axis, Preset, SplitNode},
    },
};
use vibe_tui_kit::{UiLang, UiTier, widgets::RibbonMode};

const CLIENT: ClientId = ClientId(1);
const DISPLAY: Display = Display {
    width: 120,
    height: 36,
    tier: UiTier::T3,
    lang: UiLang::Ru,
};

fn fixture(floating: bool, activity: bool) -> (MuxState, Surfaces) {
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
    let mut layout = ArrangementIntention::new(if floating {
        DesktopIntention::Floating(vec![FloatingEntry {
            id: 1,
            anchor: FloatingAnchor::nearest(Rect::new(40, 8, 46, 15), Rect::new(0, 1, 120, 35)),
        }])
    } else {
        DesktopIntention::Tiled(SplitNode::preset(Preset::Pair(Axis::Horizontal), &[1, 2]).unwrap())
    });
    if activity {
        assert!(layout.minimize(2));
    }
    let mut surfaces = Surfaces::new();
    for (id, title, command) in [
        (1, "shell", "$ pwd\r\n~/src/demo\r\n$ "),
        (2, "Dock · tests", "$ cargo test\r\n   Compiling demo"),
    ] {
        if id == 2 && floating {
            break;
        }
        let mut pane = Pane::new(wid);
        pane.title = title.into();
        pane.minimized = activity && id == 2;
        pane.activity = pane.minimized;
        pane.floating = floating;
        m.panes.insert(PaneId(id), pane);
        let mut term = Terminal::new(44, 13, 0);
        term.feed(command.as_bytes());
        surfaces.insert(PaneId(id), Arc::new(term.grid().clone()));
    }
    m.windows.insert(
        wid,
        Window::new("Код".into(), layout, PaneId(1), &s.options),
    );
    (m, surfaces)
}

fn test_views(hide_ribbon: bool) -> Views {
    let d = DISPLAY;
    let mut views = Views::default();
    views.settings = Some(settings::Settings::new(
        settings::Preview {
            ribbon: if hide_ribbon {
                RibbonMode::AutoHide
            } else {
                RibbonMode::Expanded
            },
            dock: settings::DockMode::Always,
            leader: LeaderKey::CtrlB,
            reduce_motion: false,
            tier: d.tier,
            mouse: true,
            slim: true,
            broadcast: false,
            theme: settings::Appearance::System,
        },
        vibe_tui_kit::collision::Terminal {
            macos: false,
            konsole: false,
        },
    ));
    views
}

#[path = "s2_acceptance_frames.rs"]
pub(super) mod s2;

#[test]
fn s1_acceptance_frames() {
    let Some(dir) = std::env::var_os("VIBEMUX_S1_FRAMES_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let apps = tempfile::tempdir().unwrap();
    for (name, terminal) in [("Editor", false), ("Browser", false), ("Console", true)] {
        fs::write(
            apps.path().join(format!("{name}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec={name}\nTerminal={terminal}\n"
            ),
        )
        .unwrap();
    }
    let d = DISPLAY;
    let compositor = Compositor::new(d.tier);
    for (floating, activity) in [(false, false), (true, false), (false, true)] {
        let (state, surfaces) = fixture(floating, activity);
        let model = state.snapshot();
        let mut host = ShellHost::default();
        let mut router = InputRouter::default().with_tips(ribbon::key_tips(d.lang));
        let mut views = test_views(floating || activity);
        let mut render = |views: &mut Views, bytes: &[u8]| {
            let f = dispatch(
                &mut host,
                &model,
                d,
                CLIENT,
                &surfaces,
                &mut router,
                views,
                &compositor,
                bytes,
                None,
                &mut Pending::default(),
            );
            assert_eq!(host.restart_count(), 0);
            let b = compositor.compose(d.width, d.height, &[], &f.layers);
            let rows = b
                .content
                .chunks(120)
                .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
                .collect::<Vec<_>>();
            (f.zones, rows, encode_frame(None, &b, d.tier))
        };
        let save = |name: &str, ansi: Vec<u8>| {
            fs::write(dir.join(format!("{name}-ru-T3.ansi")), ansi).unwrap()
        };
        let (zones, rows, ansi) = render(&mut views, b"");
        if activity {
            assert!(
                rows[35].contains("Dock") && rows[35].contains('●'),
                "{}",
                rows[35]
            );
            save("05-dock-activity", ansi);
        } else if floating {
            render(&mut views, b"\x1b[<0;50;8M");
            render(&mut views, b"\x1b[<1;78;12M");
            let (_, rows, ansi) = render(&mut views, b"");
            assert!(rows[12].contains(" 46×15 "), "{}", rows.join("\n"));
            save("02-float-drag-label", ansi);
            render(&mut views, b"\x1b[<1;0;1M");
            let (_, rows, ansi) = render(&mut views, b"");
            assert!(
                rows.iter().any(|r| r.contains("Слева вверху")),
                "{}",
                rows.join("\n")
            );
            save("03-corner-snap", ansi);
        } else {
            assert_eq!(zones.top, 4);
            assert!(
                rows[0].contains("Ctrl+B")
                    && rows[1].contains("Раскладка")
                    && rows[1].contains('Л')
                    && rows[4].contains("shell"),
                "{}",
                rows.join("\n")
            );
            save("01-pinned-ribbon", ansi);
            views.catalog = Some(LauncherService::new(
                Default::default(),
                SystemScanEnv {
                    xdg_application_dirs: vec![apps.path().into()],
                    ..Default::default()
                },
                Vec::new,
            ));
            render(&mut views, b"\x02");
            let start = Instant::now();
            let mut input = &b"a"[..];
            loop {
                let (_, rows, ansi) = render(&mut views, input);
                if rows
                    .iter()
                    .any(|r| r.contains("Графические приложения скрыты (2)"))
                {
                    save("04-launch-hidden-count", ansi);
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "{}",
                    rows.join("\n")
                );
                input = b"";
                std::thread::yield_now();
            }
        }
    }
}

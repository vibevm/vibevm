use ratatui_core::{
    buffer::Buffer,
    style::{Color, Modifier},
    text::Line,
    widgets::Widget,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use vibe_mux::{
    protocol::{SessionId, WindowId},
    wm::{Rect, work_area},
};
use vibe_tui_kit::{UiLang, UiTier, UiTokens};
use vibemux::{
    compositor::{Compositor, CompositorLayer, encode_frame},
    input::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers},
    shell::nav::{
        desktops::{AllDesktops, Desktop, Session, View},
        switcher::Switcher,
        windows::{AllWindows, NavIntent, WindowCard},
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
        let sessions = [
            Session {
                id: SessionId(1),
                name: "workspace",
                desktops: &desks,
            },
            Session {
                id: SessionId(2),
                name: "sandbox",
                desktops: &desks,
            },
        ];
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
                .any(|c| c.symbol() == "a" && c.modifier.contains(Modifier::BOLD))
        );
        let switcher = Switcher::new(&items, false).render(v, &scene);
        assert!(text(&switcher.cells).contains(lang.tr("[Restore]", "[Восстановить]")));
        let outer = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let mut resizes = 0;
        for (name, title, layer) in [
            (
                "03-all-desktops",
                lang.tr("All desktops", "Все столы"),
                desktops,
            ),
            (
                "04-all-windows",
                lang.tr("All windows", "Все окна"),
                windows,
            ),
            (
                "05-switcher",
                lang.tr("Switcher", "Переключатель"),
                switcher,
            ),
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
            } else if lang == UiLang::Ru
                && let Some(path) = std::env::var_os("VIBEMUX_EARLY_FRAMES_DIR")
            {
                let dir = PathBuf::from(path);
                fs::create_dir_all(&dir).unwrap();
                let suffix = if width == 120 { "" } else { "-80x24" };
                fs::write(dir.join(format!("{name}-ru-T3{suffix}.ansi")), ansi).unwrap();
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

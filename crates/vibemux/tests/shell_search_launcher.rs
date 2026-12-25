use ratatui_core::style::{Color, Modifier};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use vibe_mux::protocol::WindowId;
use vibe_tui_kit::{UiLang, UiTier};
use vibemux::{
    compositor::{Compositor, CompositorLayer, encode_frame},
    services::launcher::{Entry, LauncherService, Target},
    shell::nav::{
        launcher::{Details, LaunchAction, Launcher},
        search::{Intent, Item, Scope, Search},
    },
};

fn fixture() -> (Search, Vec<Item>) {
    let mut search = Search::default();
    let entries = ["GitUI", "git", "Git Desktop"].map(|name| Entry {
        key: name.into(),
        name: name.into(),
        terminal: name != "Git Desktop",
        favorite: name == "GitUI",
        last_started: (name == "git").then(|| "2026-12-01".into()),
        target: Target::Installed,
    });
    search.launcher = Launcher::from_snapshot(entries.into());
    search.launcher.details.insert(
        "GitUI".into(),
        Details {
            version: Some("0.27".into()),
            tui: true,
            description: "git status / git diff".into(),
        },
    );
    let items = vec![
        Item {
            name: "Git log".into(),
            preview: "  $ git log --oneline".into(),
            intent: Intent::Window(WindowId(7)),
        },
        Item {
            name: "Git review".into(),
            preview: "  diff / git status".into(),
            intent: Intent::Grid("review".into()),
        },
    ];
    (search, items)
}

fn frame(search: &Search, l: UiLang, t: UiTier, name: &str) -> String {
    let layer = search.surface(120, 36, t, l);
    assert_eq!(layer.layer, CompositorLayer::Overlay);
    assert_eq!(layer.exclusive_zone, Default::default());
    if t == UiTier::T0 {
        for c in &layer.cells.content {
            assert!(
                [c.fg, c.bg, c.underline_color]
                    .iter()
                    .all(|color| !matches!(color, Color::Rgb(..)))
            );
        }
    }
    let b = Compositor::new(t).compose(120, 36, &[], &[layer]);
    let ansi = encode_frame(None, &b, t);
    if t == UiTier::T0 {
        assert!(!String::from_utf8_lossy(&ansi).contains("8;2;"));
    }
    if l == UiLang::Ru
        && t == UiTier::T3
        && let Some(dir) = std::env::var_os("VIBEMUX_EARLY_FRAMES_DIR")
    {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join(format!("{name}-ru-T3.ansi")), ansi).unwrap();
    }
    if name == "06-search" {
        assert!(b.content.chunks(120).any(|line| {
            line[60..]
                .iter()
                .any(|c| c.symbol() == "g" && c.modifier.contains(Modifier::BOLD))
        }));
    }
    b.content.iter().map(|c| c.symbol()).collect()
}

#[test]
fn localized_overlays() {
    for l in [UiLang::Ru, UiLang::En] {
        for t in [UiTier::T3, UiTier::T0] {
            let (mut s, items) = fixture();
            s.set(Scope::All, "git", &items, l);
            let text = frame(&s, l, t, "06-search");
            assert!(text.contains(l.tr(
                "All Windows Desktops Commands Grids Settings Launch",
                "Всё Окна Столы Команды Сетки Настройки Запуск"
            )));
            assert_eq!(s.surface(84, 26, t, l).rect.width, 84);
            s.step(1);
            assert_eq!(s.activate(), Some(Intent::Grid("review".into())));
            s.set(Scope::Launch, "", &items, l);
            let text = frame(&s, l, t, "17-launcher-home");
            for label in [
                "GitUI 0.27",
                l.tr("Favorites", "Избранное"),
                l.tr("Recent", "Недавние"),
                l.tr("show all", "показать все"),
            ] {
                assert!(text.contains(label));
            }
            assert!(!text.contains("Git Desktop"));
            s.set(Scope::Launch, "GIT", &items, l);
            let text = frame(&s, l, t, "18-launcher-search");
            for label in ["[TUI] [vibe]", "[CLI] [vibe]", "Git log", "Git review"] {
                assert!(text.contains(label));
            }
            s.tab();
            let text = frame(&s, l, t, "19-launcher-actions");
            for forbidden in [
                "Установить из реестра",
                "Тип запуска",
                "Install from registry",
                "Launch type",
            ] {
                assert!(!text.contains(forbidden));
            }
            for action in LaunchAction::choices(true) {
                assert!(text.contains(action.label(l)));
                assert_eq!(s.activate(), Some(Intent::Launch("GitUI".into(), action)));
                s.step(1);
            }
        }
    }
}

#[test]
fn toggle_graphical_apps() {
    let (mut s, items) = fixture();
    for visible in [false, true, false] {
        s.set(Scope::Launch, "", &items, UiLang::En);
        let layer = s.surface(120, 36, UiTier::T3, UiLang::En);
        let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
        assert_eq!(text.contains("[GUI]"), visible);
        s.launcher.toggle(None);
    }
}

#[test]
fn gallery_does_not_wait_for_discovery() {
    let mut service = LauncherService::new(Default::default(), Default::default(), || {
        std::thread::sleep(Duration::from_millis(300));
        vec![]
    });
    let mut search = Search::default();
    let start = Instant::now();
    search.launcher = Launcher::open(&mut service);
    search.set(Scope::Launch, "", &[], UiLang::Ru);
    let _frame = search.surface(120, 36, UiTier::T3, UiLang::Ru);
    assert!(start.elapsed() < Duration::from_millis(100));
}

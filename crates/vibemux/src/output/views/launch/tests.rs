#![deny(unsafe_code)]

use super::*;
use search::{Intent, Scope};
use std::{
    fs,
    time::{Duration, Instant},
};

fn prefs(dir: &std::path::Path, key: &str, value: &str) {
    crate::prefs_test::set(dir, dir, key, value, "L1");
}
fn toggle(v: &mut Views) {
    let mut live = crate::output::views::s1_acceptance_frames::s2::Live::new(false);
    if v.settings.is_none() {
        v.load_path(
            Display {
                width: 120,
                height: 36,
                tier: vibe_tui_kit::UiTier::T3,
                lang: UiLang::En,
            },
            None,
        );
    }
    live.views = std::mem::take(v);
    live.views.page = "search";
    live.tick(b"\x14");
    *v = live.views;
}
fn open(dir: &std::path::Path) -> Views {
    let mut service = LauncherService::with_root(
        Default::default(),
        SystemScanEnv {
            path_dirs: vec![dir.into()],
            pathext: vec!["exe".into()],
            xdg_application_dirs: vec![dir.into()],
            ..Default::default()
        },
        || {
            vec![launcher::Entry {
                key: "installed".into(),
                name: "Managed".into(),
                terminal: true,
                favorite: false,
                last_started: None,
                target: Target::InstalledTui,
            }]
        },
        Some(SettingsRoot::new(dir)),
    );
    let mut views = Views::default();
    views.search.launcher = Launcher::open(&mut service);
    let start = Instant::now();
    while !views.search.launcher.poll(&mut service) {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
    }
    views.catalog = Some(service);
    views.search.set(Scope::Launch, "", &[], UiLang::En);
    views
}
fn drawer(views: &mut Views, index: isize) {
    views.search.tab();
    views.search.step(index);
    let mut out = Pending::default();
    assert!(!views.search_input(Some(K::Enter), &[], UiLang::En, &mut out));
    assert!(out.script.is_none() && !views.search.actions_open() && !views.config.error);
}
#[test]
fn click_add_tile_opens_picker() {
    use vibe_mux::wm::{self, ArrangementIntention, DesktopIntention, split::SplitNode};
    let tmp = tempfile::tempdir().unwrap();
    fs::File::create(tmp.path().join("htop.exe")).unwrap();
    let mut v = open(tmp.path());
    v.search.set(Scope::Launch, "htop", &[], UiLang::En);
    drawer(&mut v, 5);
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::Ru,
    };
    v.load_config(d);
    v.page = "search";
    v.search.set(Scope::Launch, "", &[], d.lang);
    let p = wm::project(
        &ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(1))),
        wm::Size {
            cols: d.width,
            rows: d.height,
        },
        Default::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let surface = v.search.surface(d.width, d.height, d.tier, d.lang);
    let a = surface.rect;
    assert_eq!(surface.cells[(21, 9)].symbol(), "+");
    v.pointer_event(
        (0, a.x + 21, a.y + 9),
        &p,
        &mut Default::default(),
        &mut Pending::default(),
        d,
    );
    assert!(v.search.launcher.picking);
    assert!(matches!(
        v.search.activate(),
        Some(Intent::Launch(_, Action::Favorite(true)))
    ));
}
#[test]
fn launch_survives_reload_and_add_tile_pins() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::File::create(dir.join("w3m.exe")).unwrap();
    fs::File::create(dir.join("htop.exe")).unwrap();
    let mut v = open(dir);
    v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
    let mut out = Pending::default();
    assert!(v.search_input(Some(K::Enter), &[], UiLang::En, &mut out));
    let mut entry = v
        .catalog
        .as_ref()
        .unwrap()
        .rows()
        .iter()
        .find(|e| e.name == "w3m")
        .unwrap()
        .clone();
    let Target::System(ref mut sys) = entry.target else {
        panic!()
    };
    sys.terminal = false;
    assert!(
        command(&entry, Action::NewWindow, None)
            .unwrap()
            .ends_with("remain-on-exit on")
    );
    let Target::System(ref mut sys) = entry.target else {
        panic!()
    };
    sys.terminal = true;
    assert!(
        command(&entry, Action::NewDesktop, None)
            .unwrap()
            .ends_with("remain-on-exit off")
    );
    assert!(out.script.is_some());
    let mut v = open(dir);
    let stamp = v
        .catalog
        .as_ref()
        .unwrap()
        .rows()
        .iter()
        .find(|e| e.name == "w3m")
        .unwrap()
        .last_started
        .clone()
        .unwrap();
    assert_eq!(stamp.len(), 20);
    v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
    drawer(&mut v, 5);
    v.search.set(Scope::Launch, "", &[], UiLang::En);
    v.search.step(1);
    assert_eq!(v.search.activate(), Some(Intent::AddFavorite));
    v.search_input(Some(K::Enter), &[], UiLang::En, &mut out);
    v.search.set(Scope::Launch, "htop", &[], UiLang::En);
    assert!(matches!(
        v.search.activate(),
        Some(Intent::Launch(_, Action::Favorite(true)))
    ));
    v.search_input(Some(K::Enter), &[], UiLang::En, &mut out);
    assert_eq!(
        open(dir)
            .catalog
            .unwrap()
            .rows()
            .iter()
            .filter(|e| e.favorite)
            .count(),
        2
    );
}
#[test]
fn catalogue_kind_changes_launch_policy() {
    let tmp = tempfile::tempdir().unwrap();
    for (kind, keep) in [("TUI", "off"), ("command", "on")] {
        let path = tmp.path().join(kind);
        fs::create_dir(&path).unwrap();
        let dir = path.as_path();
        fs::File::create(dir.join("git.exe")).unwrap();
        let result = crate::prefs_test::cli(dir)
            .args([
                "app",
                "--global",
                "launcher",
                "system:path:git",
                "--kind",
                &kind.to_ascii_lowercase(),
            ])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(dir.join("applications/launchers.toml").is_file());
        let mut v = open(dir);
        v.load_path(
            Display {
                width: 120,
                height: 36,
                tier: vibe_tui_kit::UiTier::T3,
                lang: UiLang::En,
            },
            Some(dir.join("settings.toml")),
        );
        v.launching = true;
        v.query = "git".into();
        let mut out = Pending::default();
        v.search_input(None, &[], UiLang::Ru, &mut out);
        assert_eq!(
            v.config.extra.kinds["system:path:git"],
            kind.to_ascii_lowercase()
        );
        if kind == "TUI" {
            // The product CLI emits lowercase; older catalogues may use uppercase.
            let entries = v.catalog.as_ref().unwrap().all();
            let entry = entries.iter().find(|r| r.key == "system:path:git").unwrap();
            assert!(
                command(entry, Action::NewWindow, Some(kind))
                    .unwrap()
                    .contains("remain-on-exit off")
            );
        }
        if kind == "command" {
            let layer = v
                .search
                .surface(120, 36, vibe_tui_kit::UiTier::T3, UiLang::Ru);
            let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("команда"), "{text}");
        }
        v.search_input(Some(K::Enter), &[], UiLang::Ru, &mut out);
        assert!(
            out.script
                .unwrap()
                .contains(&format!("remain-on-exit {keep}"))
        );
    }
}
// effect-witness: SET-VIBEMUX-LAUNCH-SHOW
// effect-witness: vibemux.launcher.kind_override
#[test]
fn persisted_filters_change_fresh_launch_results() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("settings.toml");
    let fresh = || {
        let mut v = open(dir);
        v.load_path(
            Display {
                width: 120,
                height: 36,
                tier: vibe_tui_kit::UiTier::T3,
                lang: UiLang::En,
            },
            Some(path.clone()),
        );
        v.launching = true;
        v.query = "Managed".into();
        v.search_input(None, &[], UiLang::En, &mut Pending::default());
        v
    };
    let v = fresh();
    assert!(v.search.activate().is_some());
    prefs(
        dir,
        "vibemux.launcher",
        r#"{show="terminal",kind_override={installed="gui"}}"#,
    );
    let mut v = fresh();
    assert!(v.search.activate().is_none());
    let migrated = fs::read_to_string(&path).unwrap();
    let table = vibe_settings::vibemux::parse(&migrated).unwrap();
    assert!(
        table.contains_key("agents"),
        "{migrated} error={}",
        v.config.error
    );
    assert_eq!(
        table["agents"]["launch"]["show"].as_str(),
        Some("terminal"),
        "{migrated}"
    );
    assert!(
        table
            .get("vibemux")
            .is_none_or(|v| v.get("launcher").is_none() && v.get("launch_show").is_none())
    );
    assert_eq!(
        vibe_app::UserLaunchers::load(&SettingsRoot::new(dir))
            .unwrap()
            .launcher("installed")
            .unwrap()
            .kind
            .as_deref(),
        Some("gui")
    );
    toggle(&mut v);
    assert!(fresh().search.activate().is_some());
    let read = || vibe_settings::vibemux::parse(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(read()["agents"]["launch"]["show"].as_str(), Some("all"));
    prefs(dir, "vibemux.launch_show", "terminal");
    prefs(dir, "launch.show", "terminal");
    assert!(fresh().search.activate().is_some());
    assert_eq!(read()["agents"]["launch"]["show"].as_str(), Some("all"));
    assert!(
        read()
            .get("vibemux")
            .and_then(|v| v.get("launch_show"))
            .is_none()
    );
    assert!(!read().contains_key("launch"));
}
#[test]
fn live_gallery_discovery_and_drawer_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for name in ["w3m.exe", "git.exe"] {
        fs::File::create(dir.join(name)).unwrap();
    }
    use std::io::Write;
    fs::File::create(dir.join("demo.desktop"))
        .unwrap()
        .write_all(b"[Desktop Entry]\nType=Application\nName=Demo\nExec=demo\nTerminal=false\n")
        .unwrap();
    let mut v = open(dir);
    assert_eq!(v.search.launcher.path_commands.as_deref(), Some("1"));
    assert_eq!(v.search.launcher.hidden_graphical, 1);
    assert!(matches!(v.search.activate(), Some(Intent::Launch(..))));
    for lang in [UiLang::En, UiLang::Ru] {
        let layer = v.search.surface(120, 36, vibe_tui_kit::UiTier::T3, lang);
        let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
        if lang == UiLang::En {
            assert!(
                text.contains("1 terminal app") && !text.contains("1 terminal apps"),
                "{text}"
            );
        }
        assert!(text.contains(lang.tr("hidden (1)", "скрыты (1)")));
    }
    toggle(&mut v);
    assert_eq!(v.search.launcher.hidden_graphical, 0);
    v.query = "Demo".into();
    v.search.set(Scope::Launch, "Demo", &[], UiLang::En);
    assert!(v.search.activate().is_some());
    toggle(&mut v);
    assert_eq!(v.search.launcher.hidden_graphical, 1);
    v.search.set(Scope::Launch, "Demo", &[], UiLang::En);
    assert!(v.search.activate().is_none());
    v.search.set(Scope::Launch, "git", &[], UiLang::En);
    assert!(matches!(v.search.activate(), Some(Intent::Launch(key,_)) if key == "system:path:git"));
    v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
    drawer(&mut v, 5);
    let pinned = |v: &Views| {
        v.catalog
            .as_ref()
            .unwrap()
            .rows()
            .iter()
            .any(|r| r.favorite && r.name == "w3m")
    };
    assert!(pinned(&v));
    let mut v = open(dir);
    assert!(pinned(&v));
    drawer(&mut v, 5);
    assert!(!pinned(&v));
    let mut v = open(dir);
    assert!(!pinned(&v));
    v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
    drawer(&mut v, 6);
    assert!(v.search.activate().is_none());
    assert!(
        !open(dir)
            .search
            .launcher
            .details
            .contains_key("system:path:w3m")
    );
}

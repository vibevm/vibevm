#![deny(unsafe_code)]
use super::*;
use crate::services::launcher;
use vibe_mux::{
    bus::CommandBus,
    protocol::CommandResult,
    wm::{self, ProjectedTile},
};

pub(in crate::output::views) struct Live {
    state: MuxState,
    surfaces: Surfaces,
    host: ShellHost,
    router: InputRouter,
    pub(in crate::output::views) views: Views,
    pub(in crate::output::views) rows: Vec<String>,
    ansi: Vec<u8>,
}
impl Live {
    pub(in crate::output::views) fn new(minimized: bool) -> Self {
        let (state, surfaces) = fixture(false, minimized);
        Self {
            state,
            surfaces,
            host: ShellHost::default(),
            router: InputRouter::default().with_tips(ribbon::key_tips(DISPLAY.lang)),
            views: test_views(minimized),
            rows: vec![],
            ansi: vec![],
        }
    }
    pub(in crate::output::views) fn tick(&mut self, bytes: &[u8]) -> Pending {
        let d = DISPLAY;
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
        out
    }
    fn save(&self, name: &str) {
        if let Some(dir) = std::env::var_os("VIBEMUX_S2_FRAMES_DIR").map(PathBuf::from) {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{name}-ru-T3.ansi")), &self.ansi).unwrap();
        }
    }
}

#[test]
fn green_menu_tiles_displace_neighbours() {
    for count in [2, 3] {
        for i in 0..8 {
            let mut live = Live::new(false);
            let wid = WindowId(1);
            if count == 3 {
                live.state.panes.insert(PaneId(3), Pane::new(wid));
                live.surfaces
                    .insert(PaneId(3), live.surfaces[&PaneId(2)].clone());
                let DesktopIntention::Tiled(tree) =
                    &mut live.state.windows.get_mut(&wid).unwrap().intention.desktop
                else {
                    unreachable!()
                };
                assert!(tree.vsplit(2, 3));
            }
            live.state.dispatch(
                vibe_mux::protocol::BusCommand::ToggleFloating {
                    window: wid,
                    pane: PaneId(1),
                },
                Instant::now(),
            );
            live.tick(b"\x02");
            live.tick(b">");
            if count == 2 {
                live.tick(format!("\x1b[<0;{};6M", 7 + 4 * i).as_bytes());
            } else {
                for _ in 0..i {
                    live.tick(b"\x1b[C");
                }
                live.tick(b"\r");
            }
            assert!(live.state.panes.values().all(|p| !p.floating));
            let layout = &live.state.windows[&wid].intention;
            let frame = wm::project(
                layout,
                wm::Size {
                    cols: 120,
                    rows: 36,
                },
                wm::ExclusiveZones {
                    top: 4,
                    ..Default::default()
                },
                1,
                wm::DEFAULT_MIN_TILE,
            );
            assert_eq!(frame.tiles.len(), count);
            // A split reserves one divider cell; grid slots share the boundary.
            let gap = u16::from(count == 3 || i < 4);
            let (x, w) = match i {
                2 | 3 => (0, 120),
                0 | 4 | 6 => (0, 60),
                _ => (60 + gap, 60 - gap),
            };
            let (y, h) = match i {
                0 | 1 => (4, 32),
                2 | 4 | 5 => (4, 16),
                _ => (20 + gap, 16 - gap),
            };
            assert!(
                frame.tiles.contains(&ProjectedTile::Window {
                    id: 1,
                    rect: Rect::new(x, y, w, h),
                    floating: false
                }),
                "{i}: {:?}",
                frame.tiles
            );
            for (j, t) in frame.tiles.iter().enumerate() {
                assert!(matches!(
                    t,
                    ProjectedTile::Window {
                        floating: false,
                        ..
                    }
                ));
                let a = t.rect();
                for other in &frame.tiles[..j] {
                    let b = other.rect();
                    assert!(
                        a.x + a.width <= b.x
                            || b.x + b.width <= a.x
                            || a.y + a.height <= b.y
                            || b.y + b.height <= a.y
                    );
                }
            }
            if i == 4 && count == 2 {
                live.tick(b"");
                let text = live.rows.join("\n");
                assert!(
                    text.contains("shell")
                        && text.contains("Dock")
                        && !text.contains("◱ плавает")
                        && !text.contains("◱ Плавающий стол"),
                    "{text}"
                );
                live.save("01-green-menu-tiled");
            }
        }
    }
}

#[test]
fn dock_reveals_hides_and_restores() {
    let mut live = Live::new(true);
    live.views.settings.as_mut().unwrap().draft.dock = settings::DockMode::Hide;
    live.tick(b"\x1b[<35;16;30M");
    assert!(!live.rows[35].contains("Свёрнутые"));
    live.tick(b"\x1b[<35;16;35M");
    assert!(
        live.rows[35].contains("Свёрнутые") && live.rows[35].contains("клик — вернуть"),
        "{}",
        live.rows[35]
    );
    live.save("02-dock-autohide-revealed");
    live.tick(b"");
    assert!(live.rows[35].contains("Свёрнутые"));
    live.tick(b"\x1b[<35;16;34M");
    assert!(!live.rows[35].contains("Свёрнутые"));
    let out = live.tick(b"\x1b[<0;16;35M");
    assert_eq!(out.script.as_deref(), Some("restore-window -t %2"));
}

fn installed_rows(dir: &std::path::Path) -> Vec<launcher::Entry> {
    use vibe_app::{
        Index, Installation, LauncherCatalog, Location, Method, PackageCoordinate, SettingsRoot,
        Storage,
    };
    let root = SettingsRoot::new(dir);
    let mut index = Index::default();
    for (name, menu) in [("Editor", true), ("Internal", false)] {
        let id = name.to_lowercase();
        let package = PackageCoordinate {
            group: "org.example".into(),
            name: id.clone(),
            version: "1.0.0".into(),
        };
        let key = package.key();
        let launcher = serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "executable": id, "terminal": true, "menu": menu
        }))
        .unwrap();
        index.installations.insert(
            key.clone(),
            Installation {
                content_hash: None,
                source_evidence: None,
                secret_origins: Default::default(),
                configuration: None,
                pending: None,
                slot: id.clone(),
                package,
                option: "main".into(),
                platform: "linux".into(),
                arch: "x86_64".into(),
                method: Method::Zip,
                location: Location::External {
                    app_root: dir.into(),
                },
                portable: true,
                system_launcher: None,
                launchers: vec![launcher],
                public_commands: vec![],
                path_dirs: vec![],
                version_file: vec![],
                template: None,
                migrations: vec![],
                migrated: vec![],
                extras: vec![],
                commands: Default::default(),
                features: vec![],
                parameters: Default::default(),
                license: None,
                icon: None,
                menu: Default::default(),
                steps: vec![],
                lifecycle: Default::default(),
            },
        );
        index.set_default(&id, Some(key));
    }
    let storage = Storage::load(&root).unwrap();
    let catalog = LauncherCatalog::load(&root).unwrap();
    assert_eq!(
        vibe_app::launcher_listing_all_with_system(&index, &storage, &catalog, None, false, None)
            .installations
            .len(),
        2
    );
    launcher::installed(&index, &storage, &catalog, None)
}

#[test]
fn installed_menu_only_and_graphical_count() {
    gallery(true);
}
#[test]
fn show_all_follows_drawn_footer() {
    gallery(false);
}
fn gallery(installed: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let rows = if installed {
        let rows = installed_rows(dir);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Editor");
        rows
    } else {
        fs::write(dir.join("w3m.exe"), []).unwrap();
        vec![]
    };
    fs::write(dir.join("git.exe"), []).unwrap();
    fs::write(
        dir.join("demo.desktop"),
        "[Desktop Entry]\nType=Application\nName=Demo\nExec=demo\nTerminal=false\n",
    )
    .unwrap();
    let mut live = Live::new(false);
    live.views.catalog = Some(LauncherService::new(
        Default::default(),
        SystemScanEnv {
            path_dirs: vec![dir.into()],
            pathext: vec!["exe".into()],
            xdg_application_dirs: vec![dir.into()],
            ..Default::default()
        },
        move || rows.clone(),
    ));
    live.tick(b"\x02");
    live.tick(b"a");
    let start = Instant::now();
    let footer = "Графические приложения скрыты (1) · показать все";
    while !live.rows.iter().any(|r| r.contains(footer)) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{}",
            live.rows.join("\n")
        );
        live.tick(b"");
        std::thread::yield_now();
    }
    assert_eq!(
        live.views.search.launcher.path_commands.as_deref(),
        Some("1")
    );
    if installed {
        let text = live.rows.join("\n");
        assert!(
            text.contains("Установлено через vibe  · 1")
                && text.contains("Editor")
                && !text.contains("Internal"),
            "{text}"
        );
        live.save("03-launch-installed-menu-only");
    } else {
        let d = DISPLAY;
        let a = live
            .views
            .search
            .surface(d.width, d.height, d.tier, d.lang)
            .rect;
        assert!(live.rows[usize::from(a.y + 28)].contains(footer));
        for row in [13, 28] {
            live.tick(format!("\x1b[<0;{};{}M", a.x + 42, a.y + row).as_bytes());
            assert_eq!(live.views.catalog.as_ref().unwrap().show_all, row == 28);
        }
    }
}

#[path = "shell_effects.rs"]
mod shell_effects;
